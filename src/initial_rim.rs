//! Initial straight crossings between numbered endpoints and the physical rim.
//! All ownership sets here are scratch space used before the first DFS step.
use super::rim_geometry::Labels;
use super::{opposite, Board, CutState, WALL};

struct Ray {
    number: usize,
    anchor: usize,     // rank of a boundary clue of this number
    other_end: bool,   // starts at the other clue
    end: usize,        // rank where the ray reaches the rim
    cells: Vec<usize>, // excludes its starting clue, includes the rim cell
    direction: usize,
    has_clue: bool,
}

fn alternates(a: usize, b: usize, c: usize, d: usize) -> bool {
    let (lo, hi) = (a.min(b), a.max(b));
    c != lo && c != hi && d != lo && d != hi && ((lo < c && c < hi) != (lo < d && d < hi))
}

impl<C: CutState> Board<C> {
    fn initial_rim_slots(&self) -> Vec<(usize, u8, Labels)> {
        let (w, h, s) = (self.shared.width, self.shared.height, self.shared.stride);
        if C::CONSTRAINED || w < 2 || h < 2 {
            return Vec::new();
        }
        let rim = super::rim_geometry::perimeter(w, h, s);
        let mut anchored = Labels::default();
        for &c in &rim {
            let k = self.shared.clue[c] as usize;
            if k != 0 {
                anchored.insert(k);
            }
        }
        if anchored.len() < 2 {
            return Vec::new();
        }
        let mut ranks = vec![usize::MAX; self.edge.len()];
        for (rank, &c) in rim.iter().enumerate() {
            ranks[c] = rank;
        }
        let mut rays = Vec::new();
        let mut owners = vec![None; self.edge.len()];
        for k in 1..self.done.len() {
            let ends = [self.end_pos[k] as usize, self.end_pos[k | 256] as usize];
            for &c in &ends {
                let mut one = Labels::default();
                one.insert(k);
                owners[c] = Some(one);
            }
            for &anchor in &ends {
                if ranks[anchor] == usize::MAX {
                    continue;
                }
                for &start in &ends {
                    for direction in 0..4 {
                        let mut q = start;
                        let mut cells = Vec::new();
                        let mut has_clue = false;
                        loop {
                            let next = self.neighbor(q, direction);
                            if self.shared.clue[next] == WALL {
                                break;
                            }
                            q = next;
                            cells.push(q);
                            has_clue |= self.shared.clue[q] != 0;
                        }
                        if ranks[anchor] != ranks[q] {
                            rays.push(Ray {
                                number: k,
                                anchor: ranks[anchor],
                                other_end: start != anchor,
                                end: ranks[q],
                                cells,
                                direction,
                                has_clue,
                            });
                        }
                    }
                }
            }
        }
        let mut axes = vec![0u8; self.edge.len()];
        loop {
            let mut changed = false;
            for cut in &rays {
                if cut.has_clue || cut.cells.is_empty() || cut.cells.len() >= self.done.len() {
                    continue;
                }
                let mut needed = Labels::default();
                for path in &rays {
                    if !path.other_end
                        || path.number == cut.number
                        || !alternates(path.anchor, path.end, cut.anchor, cut.end)
                    {
                        continue;
                    }
                    // Extend the other path to the rim through cells already
                    // reserved for labels other than the cut's owner. If that
                    // extension also misses the ray, alternating boundary ends
                    // force the real numbered path to occupy a slot on the ray.
                    if path.cells.iter().all(|&c| {
                        owners[c].is_some_and(|labels| !labels.contains(cut.number))
                            && !cut.cells.contains(&c)
                    }) {
                        needed.insert(path.number);
                    }
                }
                if needed.len() != cut.cells.len() {
                    continue;
                }
                // A real rim-to-rim path divides every other label into two
                // sides. Its unique crossing in a saturated cut separates the
                // labels on the starting side from those on the far side.
                let mut before = vec![Labels::default(); self.done.len()];
                let mut after = before.clone();
                for x in 1..self.done.len() {
                    if !needed.contains(x) {
                        continue;
                    }
                    let a = ranks[self.end_pos[x] as usize];
                    let b = ranks[self.end_pos[x | 256] as usize];
                    if a == usize::MAX || b == usize::MAX || !alternates(a, b, cut.anchor, cut.end)
                    {
                        continue;
                    }
                    for y in 1..self.done.len() {
                        if x == y || !needed.contains(y) {
                            continue;
                        }
                        let y_anchor = ranks[self.end_pos[y] as usize]
                            .min(ranks[self.end_pos[y | 256] as usize]);
                        if alternates(a, b, cut.anchor, y_anchor) {
                            before[y].insert(x);
                            after[x].insert(y);
                        } else {
                            before[x].insert(y);
                            after[y].insert(x);
                        }
                    }
                }
                let mut fixed = Labels::default();
                for &cell in &cut.cells {
                    if let Some(set) = owners[cell] {
                        if set.len() == 1 {
                            fixed = fixed.union(set);
                        }
                    }
                }
                for (i, &c) in cut.cells.iter().enumerate() {
                    axes[c] |= if cut.direction % 2 == 0 { 10 } else { 5 };
                    let mut new = owners[c].map_or(needed, |old| old.intersect(needed));
                    for k in 1..self.done.len() {
                        if before[k].len() > i
                            || after[k].len() >= cut.cells.len() - i
                            || (fixed.contains(k) && owners[c].is_none_or(|set| set.len() != 1))
                        {
                            new.remove(k);
                        }
                    }
                    if owners[c] != Some(new) {
                        changed = true;
                        owners[c] = Some(new);
                    }
                }
            }
            if !changed {
                break;
            }
        }
        axes.into_iter()
            .enumerate()
            .filter(|&(_, axis)| axis != 0)
            .map(|(c, axis)| (c, axis, owners[c].unwrap()))
            .collect()
    }

    pub(super) fn seed_initial_rim(&mut self) {
        let mut edges = Vec::new();
        for (c, axis, _owners) in self.initial_rim_slots() {
            #[cfg(feature = "rim-owners")]
            if _owners.len() == 1 {
                let owner = (1..self.done.len()).find(|&n| _owners.contains(n)).unwrap();
                if self.reserve_rim_owner(c, owner as u8) { super::rim::count_owner(0); }
            }
            for d in 0..4 {
                if axis & (1 << d) != 0 {
                    let n = self.neighbor(c, d);
                    edges.push(if c < n { (c, d) } else { (n, opposite(d)) });
                }
            }
        }
        edges.sort_unstable();
        edges.dedup();
        for (c, d) in edges {
            self.set_line(c, d);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Puzzle;
    use crate::search::NoCut;

    #[test]
    fn nested_crossings_fix_lanes_and_their_owners() {
        // The top pair ends just above a stack of full-width lanes. Each
        // lane has to cross the ray below it, in boundary order.
        const N: usize = 9;
        for lanes in 1..=5 {
            let mut p = Puzzle {
                width: N,
                height: N,
                pairs: 1 + lanes,
                cells: vec![0; N * N],
            };
            p.cells[N / 2] = 1;
            p.cells[(N - 1 - lanes) * N + N / 2] = 1;
            for i in 0..lanes {
                let row = (N - lanes + i) * N;
                p.cells[row] = (i + 2) as u16;
                p.cells[row + N - 1] = (i + 2) as u16;
            }
            for d in 0..8 {
                let q = p.transformed(d);
                let raw = Board::<NoCut>::new_unseeded(&q);
                let slots = raw.initial_rim_slots();
                let seeded = Board::<NoCut>::new(&q);
                assert!(seeded.consistent);
                for i in 0..lanes {
                    let (x, y) = p.transform_xy((N / 2, N - lanes + i), d);
                    let cell = (y + 1) * raw.shared.stride + x + 1;
                    let axis = if d & 1 == 0 { 10 } else { 5 };
                    let &(_, actual, set) = slots.iter().find(|s| s.0 == cell).unwrap();
                    assert_eq!(actual, axis);
                    assert!(set.len() == 1 && set.contains(i + 2));
                    assert_eq!(seeded.edges(cell) & axis, axis);
                }
            }
        }
    }
}
