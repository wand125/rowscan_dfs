//! Periodic representative check on disjoint, numbered path segments.
use super::{Board, CutState, SolutionQuery};
use crate::contact_check::{classify,Contact};
use std::cell::RefCell;
use std::sync::atomic::{AtomicU64,Ordering};

static COUNTS:[AtomicU64;5]=[const {AtomicU64::new(0)};5];
pub fn contact_period_totals()->[u64;5]{
    std::array::from_fn(|i|COUNTS[i].load(Ordering::Relaxed))
}
#[derive(Default)]
struct Scratch {
    slot:Vec<usize>, index:Vec<usize>, starts:Vec<usize>, lengths:Vec<usize>,
    contacts:Vec<(usize,usize,usize,usize,usize)>,
    rows:Vec<Vec<Contact>>,
}
thread_local! { static SCRATCH: RefCell<Scratch> = RefCell::default(); }

// The two local routes retain their four ends. Only cells already occupied by the
// two segments are used. Unassigned suffixes can therefore be attached unchanged.
fn has_shorter_exchange(rows:&[Vec<Contact>])->bool{
    for (i,first) in rows.iter().enumerate(){
        if first.is_empty(){continue;}
        let (mut low,mut high): (Option<Contact>,Option<Contact>)=(None,None);
        for last in &rows[i+1..]{
            if let (Some(lo),Some(hi))=(low,high){
                for x in first{for y in last{
                    if lo.b < x.b.min(y.b) && x.b.max(y.b) < hi.b &&
                        y.a-x.a + hi.b-lo.b > lo.a.abs_diff(hi.a) + x.b.abs_diff(y.b) + 4 {
                        return true;
                    }
                }}
            }
            for &c in last{
                if low.is_none_or(|p|c.b<p.b){low=Some(c);}
                if high.is_none_or(|p|p.b<c.b){high=Some(c);}
            }
        }
    }
    false
}

impl Scratch {
    fn collect_path<C: CutState>(&mut self, b: &Board<C>, start: usize) {
        if self.slot[start] != usize::MAX { return; }
        let first_edges = b.edges(start) & 15;
        if first_edges == 0 { return; }
        let direction = first_edges.trailing_zeros() as usize;
        let second = b.neighbor(start, direction);
        let second_edges = b.edges(second) & 15;
        let mut back = 1 << ((direction + 2) % 4);
        let slot = self.starts.len();
        self.slot[start] = slot;
        self.index[start] = 0;
        self.slot[second] = slot;
        self.index[second] = 1;
        let mut length = 2;
        if second_edges & !back != 0 {
            let label = b.shared.clue[start];
            let mut c = second;
            let mut edges = second_edges;
            if slot != 0 { self.record_neighbors(b, start, first_edges, slot, 0, label); }
            loop {
                if slot != 0 { self.record_neighbors(b, c, edges, slot, length - 1, label); }
                let forward = edges & !back;
                if forward == 0 { break; }
                debug_assert!(forward.is_power_of_two());
                let d = forward.trailing_zeros() as usize;
                c = b.neighbor(c, d);
                back = 1 << ((d + 2) % 4);
                edges = b.edges(c) & 15;
                self.slot[c] = slot;
                self.index[c] = length;
                length += 1;
            }
        }
        self.starts.push(start);
        self.lengths.push(length);
    }

    #[inline]
    fn record_neighbors<C: CutState>(&mut self, b: &Board<C>, c: usize, edges: u8,
        slot: usize, pos: usize, label: u16) {
        // A drawn edge leads along this same path. Each other contact is emitted
        // when the second of its two paths is indexed, in the original tuple order.
        let mut sides = !edges & 15;
        while sides != 0 {
            let d = sides.trailing_zeros() as usize;
            sides &= sides - 1;
            let n = b.neighbor(c, d);
            let earlier = self.slot[n];
            if earlier < slot && self.lengths[earlier] >= 3
                && b.shared.clue[self.starts[earlier]] != label {
                self.contacts.push((earlier, slot, self.index[n], pos, (d+2)%4));
            }
        }
    }

    fn examine<C:CutState>(&mut self,b:&Board<C>,only:Option<(usize,usize)>)->Option<(usize,usize)>{
        self.slot.resize(b.edge.len(),usize::MAX);
        self.index.resize(b.edge.len(),0);
        self.slot.fill(usize::MAX);
        self.starts.clear();self.lengths.clear();self.contacts.clear();
        if let Some((a,z))=only{
            self.collect_path(b,a);
            self.collect_path(b,z);
        }else{
            for &start in &b.shared.contact_starts{self.collect_path(b,start);}
        }
        self.contacts.sort_unstable();
        let mut pos=0;
        while pos<self.contacts.len(){
            let (a,z,_,_,_)=self.contacts[pos];
            let end=pos+self.contacts[pos..].partition_point(|v|(v.0,v.1)==(a,z));
            let group=&self.contacts[pos..end];
            if group.len()>=4 {
                for swap in [false,true]{
                    let (owner,other)=if swap{(z,a)}else{(a,z)};
                    let (al,bl)=(self.lengths[owner],self.lengths[other]);
                    // A completed line can be traversed from either clue. An open
                    // arm has a single source, so its order begins at that clue.
                    let af=b.done[b.shared.clue[self.starts[owner]] as usize]!=0;
                    let bf=b.done[b.shared.clue[self.starts[other]] as usize]!=0;
                    self.rows.resize_with(al.max(self.rows.len()),Vec::new);
                    let rows=&mut self.rows[..al];
                    rows.iter_mut().for_each(Vec::clear);
                    for &(_,_,x,y,_) in group {
                        let (a,b)=if swap {(y,x)} else {(x,y)};
                        rows[a].push(Contact{a,b});
                    }
                    for ar in 0..=usize::from(af) {
                        if ar == 1 {
                            // Restore the initial orientation of the other path while
                            // reversing this one. Preserve insertion order inside a row.
                            rows.reverse();
                            for c in rows.iter_mut().flatten() {
                                c.a = al-1-c.a;
                                if bf { c.b = bl-1-c.b; }
                            }
                        }
                        for br in 0..=usize::from(bf) {
                            if br == 1 {
                                for c in rows.iter_mut().flatten() { c.b = bl-1-c.b; }
                            }
                            if classify(rows,al,bl).is_some() && has_shorter_exchange(rows){
                                return Some((self.starts[owner],self.starts[other]));
                            }
                        }
                    }
                }
            }
            pos=end;
        }
        None
    }
}

impl<C:CutState> Board<C>{
    pub(super) fn periodic_contact(&mut self,q:&SolutionQuery)->bool{
        if self.remaining==0 || C::CONSTRAINED{return false;}
        let only=self.contact_pair;
        if only.is_none() && self.steps < self.contact_next.max(q.contact_period){return false;}
        COUNTS[usize::from(only.is_some())].fetch_add(1,Ordering::Relaxed);
        let hit=SCRATCH.with(|s|s.borrow_mut().examine(self,only));
        self.contact_pair=if q.contact_recover{hit}else{None};
        self.contact_next=self.steps.saturating_add(q.contact_period);
        if let Some((a,b))=hit{
            COUNTS[2+usize::from(only.is_some())].fetch_add(1,Ordering::Relaxed);
            if self.done[self.shared.clue[a] as usize]==0 || self.done[self.shared.clue[b] as usize]==0{
                COUNTS[4].fetch_add(1,Ordering::Relaxed);
            }
            return true;
        }
        false
    }
}