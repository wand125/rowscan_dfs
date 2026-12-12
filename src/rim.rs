//! Short cuts from a numbered endpoint to the physical rim of the board.
use super::{bit, opposite, Board, CutState, WALL};
use std::sync::Arc;

const PERIOD: u16 = 400;
const MAX_RAY: usize = 5;

#[derive(Clone)]
pub(super) struct RimProbe {
    rim: Arc<[usize]>,
    skip: u16,
    pub(super) checks: u64,
    pub(super) hits: u64,
}

use super::rim_geometry::{perimeter, Labels};
enum Deduction {
    Impossible,
    Edges(Vec<(usize, usize)>, Vec<(usize, u8)>),
}

impl<C: CutState> Board<C> {
    #[cfg(feature = "rim-owners")]
    pub(super) fn reserve_rim_owner(&mut self, c: usize, owner: u8) -> bool {
        let label = self.state(c);
        if label != 0 {
            if label == WALL || label as u8 != owner {
                self.fail();
                return true;
            }
            return false;
        }
        if self.rim_owner.is_empty() {
            self.rim_owner.resize(self.edge.len(), 0);
        }
        let old = self.rim_owner[c];
        if old == owner { return false; }
        if old != 0 || self.done[owner as usize] != 0 {
            count_owner(4);
            self.fail();
        } else {
            self.log(super::RIM_OWNER, c, 0);
            self.rim_owner[c] = owner;
        }
        true
    }

    pub(super) fn begin_rim_probe(&mut self) {
        let (w, h, s) = (self.shared.width, self.shared.height, self.shared.stride);
        if C::CONSTRAINED || w < 2 || h < 2 {
            return;
        }
        let rim = perimeter(w, h, s);
        self.rim_probe = Some(RimProbe {
            rim: rim.into(),
            skip: 0,
            checks: 0,
            hits: 0,
        });
    }

    pub(super) fn apply_sampled_rim(&mut self) -> bool {
        let Some(probe) = self.rim_probe.as_mut() else {
            return false;
        };
        if probe.skip != 0 {
            probe.skip -= 1;
            return false;
        }
        probe.skip = PERIOD - 1;
        probe.checks += 1;
        let result = self.rim_deduction(&self.rim_probe.as_ref().unwrap().rim);
        match result {
            Deduction::Impossible => self.fail(),
            Deduction::Edges(edges, _owners) => {
                let mut _reserved = false;
                #[cfg(feature = "rim-owners")]
                for (c, owner) in _owners {
                    if self.reserve_rim_owner(c, owner) {
                        count_owner(1);
                        _reserved = true;
                        if !self.consistent { break; }
                    }
                }
                #[cfg(feature = "rim-owners")]
                if _reserved && edges.is_empty() { count_owner(2); }
                if edges.is_empty() && !_reserved {
                    return false;
                }
                for (c, d) in edges {
                    self.set_line(c, d);
                }
            }
        }
        self.rim_probe.as_mut().unwrap().hits += 1;
        true
    }

    fn rim_deduction(&self, rim: &[usize]) -> Deduction {
        let contacts: Vec<_> = rim
            .iter()
            .enumerate()
            .filter_map(|(rank, &c)| {
                let state = self.state(c);
                (state != 0 && state != WALL).then_some((rank, (state & 255) as usize))
            })
            .collect();
        let mut edges = Vec::new();
        #[allow(unused_mut)]
        let mut owners = Vec::new();
        for &(anchor, owner) in &contacts {
            if self.done[owner] != 0 {
                continue;
            }
            for id in [owner, owner | 256] {
                let start = self.end_pos[id] as usize;
                for d in 0..4 {
                    let mut ray = [0; MAX_RAY];
                    let mut q = start;
                    let mut len = 0;
                    while len < MAX_RAY && self.shared.clue[self.neighbor(q, d)] != WALL {
                        q = self.neighbor(q, d);
                        ray[len] = q;
                        len += 1;
                    }
                    if self.shared.clue[self.neighbor(q, d)] != WALL {
                        continue;
                    }
                    let end = self.rim_rank(q);
                    if end == anchor {
                        continue;
                    }
                    let (lo, hi) = (anchor.min(end), anchor.max(end));
                    let mut inside = Labels::default();
                    let mut outside = Labels::default();
                    for &(pos, n) in &contacts {
                        if lo < pos && pos < hi {
                            inside.insert(n);
                        }
                        if pos < lo || hi < pos {
                            outside.insert(n);
                        }
                    }
                    // The owner's path from its rim contact to its endpoint, followed
                    // by the ray, joins two rim positions. Any label touching both
                    // open arcs between them must meet the ray (paths are disjoint).
                    let mut needed = inside.intersect(outside);
                    needed.remove(owner);
                    let demand = needed.len();
                    if demand == 0 {
                        continue;
                    }
                    let slots = &ray[..len];
                    let mut free = 0;
                    for &c in slots {
                        match self.state(c) {
                            0 => free += 1,
                            WALL => {}
                            label => needed.remove((label & 255) as usize),
                        }
                    }
                    if needed.len() > free {
                        return Deduction::Impossible;
                    }
                    // Once each missing path needs its own free slot, disjoint
                    // paths must appear in the same order from the anchor on
                    // either open rim arc and from the start along the ray.
                    #[cfg(feature = "rim-owners")]
                    if free > 0 && free == needed.len() {
                        let mut ordered = [0u8; MAX_RAY];
                        let mut used = Labels::default();
                        let mut i = 0;
                        for &(_, k) in contacts.iter().filter(|&&(p, _)| p > anchor)
                            .chain(contacts.iter().take_while(|&&(p, _)| p < anchor)) {
                            if needed.contains(k) && !used.contains(k) {
                                ordered[i] = k as u8;
                                i += 1;
                                used.insert(k);
                                if i == free { break; }
                            }
                        }
                        debug_assert_eq!(i, free);
                        for (&c, &k) in slots.iter().filter(|&&c| self.state(c) == 0).zip(&ordered) {
                            owners.push((c, k));
                            for t in [(d + 1) % 4, (d + 3) % 4] {
                                let e = self.edges(c);
                                if e & (bit(t) << 4) != 0 { return Deduction::Impossible; }
                                if e & bit(t) == 0 {
                                    let n = self.neighbor(c,t);
                                    edges.push(if c < n { (c,t) } else { (n,opposite(t)) });
                                }
                            }
                        }
                    }
                    // Each slot must carry a different line. Ordinary cells cannot
                    // turn along the ray: the next slot, endpoint or wall blocks it.
                    if demand != len || slots.iter().any(|&c| self.shared.clue[c] != 0) {
                        continue;
                    }
                    for &c in slots {
                        for t in [(d + 1) % 4, (d + 3) % 4] {
                            let e = self.edges(c);
                            if e & (bit(t) << 4) != 0 {
                                return Deduction::Impossible;
                            }
                            if e & bit(t) == 0 {
                                let n = self.neighbor(c, t);
                                edges.push(if c < n { (c, t) } else { (n, opposite(t)) });
                            }
                        }
                    }
                }
            }
        }
        edges.sort_unstable();
        edges.dedup();
        Deduction::Edges(edges, owners)
    }

    // Same clockwise order as begin_rim_probe, counting each corner once.
    fn rim_rank(&self, c: usize) -> usize {
        let (w, h, s) = (self.shared.width, self.shared.height, self.shared.stride);
        let (x, y) = (c % s, c / s);
        if y == 1 {
            x - 1
        } else if x == w {
            w + y - 2
        } else if y == h {
            w + h - 2 + w - x
        } else {
            debug_assert_eq!(x, 1);
            2 * w + h - 3 + h - y
        }
    }
}

#[cfg(feature = "owner-stats")]
pub(crate) static COUNTS: [std::sync::atomic::AtomicU64; 5] =
    [const { std::sync::atomic::AtomicU64::new(0) }; 5];
#[cfg(feature = "rim-owners")]
pub(super) fn count_owner(_i: usize) {
    #[cfg(feature = "owner-stats")]
    COUNTS[_i].fetch_add(1, std::sync::atomic::Ordering::Relaxed);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Puzzle;
    fn fixture() -> Board {
        let p = Puzzle::parse("-----\n..1..\n.....\n.2...\n.....\n.1.2.\n-----\n").unwrap();
        let mut b = Board::new_unseeded(&p);
        b.begin_rim_probe();
        b
    }
    #[test]
    fn saturated_slot_needs_vertical_edges() {
        let mut b = fixture();
        let c = 3 * b.shared.stride + 1;
        assert!(b.apply_sampled_rim());
        assert_eq!(b.edges(c) & 5, 5);
        assert_eq!(b.rim_probe.as_ref().unwrap().hits, 1);
    }
    #[test]
    fn blocked_slot_is_impossible() {
        let mut b = fixture();
        let c = 3 * b.shared.stride + 1;
        b.make_unused(c);
        assert!(b.consistent);
        assert!(b.apply_sampled_rim());
        assert!(!b.consistent);
    }
    #[test]
    fn consecutive_checks_do_not_credit_an_existing_line() {
        let mut b = fixture();
        assert!(b.apply_sampled_rim());
        assert!(b.consistent);
        for _ in 0..PERIOD {
            assert!(!b.apply_sampled_rim());
        }
        let p = b.rim_probe.as_ref().unwrap();
        assert_eq!((p.checks, p.hits), (2, 1));
        for (rank, &c) in p.rim.iter().enumerate() {
            assert_eq!(b.rim_rank(c), rank);
        }
    }
}

#[cfg(all(test, feature = "rim-owners"))]
mod owner_tests {
    use super::*;
    use crate::Puzzle;

    #[test]
    fn ordered_crossings_and_branch_local_owners() {
        let puzzle = Puzzle::parse("-------\n12.....\n.......\n.......\n..3....\n.......\n.......\n12..3..\n-------\n").unwrap();
        let mut board = Board::<super::super::NoCut>::new_unseeded(&puzzle);
        board.begin_rim_probe();
        let outer = 4 * board.shared.stride + 1;
        let inner = outer + 1;
        let root = board.trail.len();
        assert!(board.apply_sampled_rim());
        assert!(board.consistent);
        assert_eq!((board.rim_owner[inner], board.rim_owner[outer]), (2, 1));
        assert_eq!((board.edges(inner) & 5, board.edges(outer) & 5), (5, 5));
        let parent = board.trail.len();
        let mut worker = board.snapshot();
        worker.put_label(inner, 1);
        assert!(!worker.consistent);
        worker.rollback_to(parent);
        worker.put_label(inner, 2);
        assert!(worker.consistent);
        assert_eq!(board.state(inner), 0);
        worker.rollback_to(root);
        assert_eq!((worker.rim_owner[inner], worker.rim_owner[outer]), (0, 0));
        assert_eq!(worker.edges(inner) & 5, 0);
        assert_eq!(board.rim_owner[inner], 2);
    }
}
