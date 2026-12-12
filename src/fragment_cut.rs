//! Optional fragment-aware row/column cuts for the winner of a direction race.
use super::{bit, opposite, Board, CutState, D, R};

#[derive(Clone, Copy, Default)]
pub(super) enum Mode {
    #[default]
    Off,
    Sample { skip: u8, checks: u32, hits: u32 },
    Active,
}

impl Mode {
    pub(super) fn start() -> Self {
        Self::Sample { skip: 0, checks: 0, hits: 0 }
    }

    pub(super) fn finish(&mut self) -> (u32, u32, bool) {
        let Self::Sample { checks, hits, .. } = *self else {
            return (0, 0, false);
        };
        let enabled = hits >= 5 && hits * 100 >= checks;
        *self = if enabled { Self::Active } else { Self::Off };
        (checks, hits, enabled)
    }
}

impl<C: CutState> Board<C> {
    // Called only after the ordinary cut passes. Sampling never writes to the
    // board or changes the candidate's DFS order, even if the race extends.
    pub(super) fn sample_cut(&mut self) {
        if self.steps >= 10_000 {
            return;
        }
        let Mode::Sample { skip, .. } = &mut self.pruning.data_mut().fragment else {
            return;
        };
        let inspect = *skip == 0;
        *skip = (*skip + 1) & 7;
        if inspect {
            let hit = !matches!(self.fragment_cut(), Ok(edges) if edges.is_empty());
            if let Mode::Sample { checks, hits, .. } = &mut self.pruning.data_mut().fragment {
                *checks += 1;
                *hits += u32::from(hit);
            }
        }
    }

    pub(super) fn enforce_cut(&mut self) -> bool {
        #[cfg(feature = "stats")]
        { self.stats.cut_checks += 1; }
        let required = match self.fragment_cut() {
            Ok(edges) => edges,
            Err(axis) => {
                #[cfg(feature = "stats")]
                if axis == R { self.stats.cut_fail_x += 1; } else { self.stats.cut_fail_y += 1; }
                let _ = axis;
                return false;
            }
        };
        if required.is_empty() {
            return true;
        }
        // Collect before drawing: a line may immediately close another
        // required edge. set_line must see that conflict.
        for (c, d) in required {
            self.set_line(c, d);
        }
        self.propagate()
    }

    // Err identifies the deficient axis. Ok contains only undecided edges.
    fn fragment_cut(&self) -> Result<Vec<(usize, usize)>, usize> {
        let (w, h, s) = (self.shared.width, self.shared.height, self.shared.stride);
        let (mut x_need, mut y_need) = self.cut_demand();
        for (need, n) in [(&mut x_need, w), (&mut y_need, h)] {
            let mut sum = 0;
            for v in &mut need[1..n] {
                sum += *v;
                // Ignore zero-demand cuts even when all edges are closed.
                *v = if sum == 0 { -1 } else { sum };
            }
        }
        for y in 1..=h {
            for x in 1..=w {
                let e = self.edges(y * s + x);
                x_need[x] -= i16::from(e & 0x22 == 0);
                y_need[y] -= i16::from(e & 0x44 == 0);
            }
        }
        if x_need[1..w].iter().chain(&y_need[1..h]).all(|&v| v < 0) {
            return Ok(Vec::new());
        }

        // Each unfinished pair with ends on opposite sides needs odd crossing
        // parity. A whole anonymous path will belong to one pair, so it can
        // contribute at most one such crossing, and only between its tips.
        // Walking from both tips avoids maintaining a fragment index on undo.
        for y in 1..=h {
            for x in 1..=w {
                let start = y * s + x;
                if !(self.edges(start) & 15).is_power_of_two() || self.state(start) != 0 {
                    continue;
                }
                let mut c = start;
                let mut back = 0;
                loop {
                    let next = self.edges(c) & 15 & !back;
                    if next == 0 { break; }
                    let d = next.trailing_zeros() as usize;
                    c = self.neighbor(c, d);
                    back = bit(opposite(d));
                }
                if start < c {
                    let end_x = c % s;
                    for v in &mut x_need[x.min(end_x)..x.max(end_x)] { *v -= 1; }
                    for v in &mut y_need[y..c / s] { *v -= 1; }
                }
            }
        }
        // Equality leaves no spare crossing, so every open edge is mandatory.
        let mut required = Vec::new();
        for (need, n, len, step, along, d) in
            [(&x_need, w, h, 1, s, R), (&y_need, h, w, s, 1, D)]
        {
            for (i, &v) in need.iter().enumerate().take(n).skip(1) {
                if v > 0 { return Err(d); }
                if v == 0 {
                    for j in 1..=len {
                        let c = i * step + j * along;
                        if self.free(c) & bit(d) != 0 { required.push((c, d)); }
                    }
                }
            }
        }
        Ok(required)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::search::CutCapacity;
    use crate::Puzzle;

    fn fixture(width: usize, height: usize) -> Board<CutCapacity> {
        let mut cells = vec![0; width * height];
        cells[0] = 1;
        cells[width * height - 1] = 1;
        Board::new_unseeded(&Puzzle { width, height, pairs: 1, cells })
    }

    #[test]
    fn sampling_requires_both_a_minimum_and_a_rate() {
        for (checks, hits, enabled) in [(4, 4, false), (500, 5, true), (501, 5, false)] {
            let mut mode = Mode::Sample { skip: 0, checks, hits };
            assert_eq!(mode.finish(), (checks, hits, enabled));
            assert_eq!(matches!(mode, Mode::Active), enabled);
        }
    }

    #[test]
    fn a_returning_fragment_cannot_connect_opposite_sides() {
        for d in [R, D] {
            let mut b = fixture(6, 6);
            let s = b.shared.stride;
            let (step, along, side) = if d == R { (1, s, D) } else { (s, 1, R) };
            let mut draw = |c: usize, dir: usize| {
                let q = b.neighbor(c, dir);
                b.edge[c] |= bit(dir);
                b.edge[q] |= bit(opposite(dir));
            };
            // Detour across the cut and back. The two tips are on the same side.
            draw(3 * step + 2 * along, d);
            draw(4 * step + 2 * along, side);
            draw(4 * step + 3 * along, side);
            draw(3 * step + 4 * along, d);
            for j in [1, 3, 5, 6] {
                b.set_noline(3 * step + j * along, d);
            }
            assert!(b.cut_capacity_scanned_ok());
            assert_eq!(b.fragment_cut(), Err(d));
            b.rollback_to(0);
            for j in [1, 3, 5] { b.set_noline(3 * step + j * along, d); }
            assert_eq!(b.fragment_cut(), Ok(vec![(3 * step + 6 * along, d)]));
        }
    }

    #[test]
    fn sample_without_mutation_then_complete_and_undo() {
        let mut b = fixture(5, 1);
        b.pruning.interval = 1;
        b.pruning.fragment = Mode::start();
        let before = (b.edge.clone(), b.label.clone(), b.end_pos, b.done.clone());
        for _ in 0..33 { assert!(b.cut_capacity_ok()); }
        b.steps = 10_000;
        for _ in 0..8 { assert!(b.cut_capacity_ok()); }
        assert_eq!(b.pruning.fragment.finish(), (5, 5, true));
        assert_eq!(b.trail.len(), 0);
        assert_eq!(b.edge, before.0);
        let mut copy = b.snapshot();
        assert!(copy.next_cell().is_none());
        assert!(copy.consistent);
        assert_eq!(copy.remaining, 0);
        copy.rollback_to(0);
        assert_eq!((copy.edge, copy.label, copy.end_pos, copy.done), before);
        assert_eq!(copy.remaining, 1);
    }
}
