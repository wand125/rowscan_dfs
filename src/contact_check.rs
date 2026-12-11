// Finished-board diagnostic. All path positions and contacts refer to the input grid.
use crate::Puzzle;
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug)]
pub(crate) struct Contact { pub a: usize, pub b: usize }

pub struct Finding {
    pub labels: [u16; 2],
    pub reason: &'static str,
    pub contacts: Vec<[usize; 2]>,
    pub alternative: Option<Vec<u8>>,
}

fn neighbors(c: usize, w: usize, h: usize) -> impl Iterator<Item = (usize, usize)> {
    [c.checked_sub(w), (c%w+1<w).then_some(c+1), (c/w+1<h).then_some(c+w),
        (!c.is_multiple_of(w)).then(|| c-1)]
        .into_iter().enumerate().filter_map(|(d,n)| n.map(|n|(d,n)))
}

fn paths(p: &Puzzle, links: &[u8]) -> Vec<Vec<usize>> {
    let mut paths=vec![Vec::new();p.pairs+1];
    for (c,&label) in p.cells.iter().enumerate() {
        if label==0 || !paths[label as usize].is_empty() { continue; }
        let path=&mut paths[label as usize];
        let (mut cur,mut prev)=(c,None);
        loop {
            path.push(cur);
            let next=neighbors(cur,p.width,p.height).find(|&(d,n)| Some(n)!=prev && links[cur]&(1<<d)!=0);
            let Some((_,n))=next else {break};
            prev=Some(cur); cur=n;
        }
    }
    paths
}

// The reference tests the final state of each pattern. An earlier match may expire.
#[derive(Default)]
struct Turn { stage:u8, threshold:i32 }
impl Turn {
    fn advance(&mut self, before:i32, after:i32) {
        match (self.stage,after<before) {
            (0|1,true)=>{self.stage=1;self.threshold=before;}
            (1,false)=>self.stage=2,
            (2,true)=>self.stage=3,
            (3,false)=>self.stage=0,
            _=>()
        }
    }
    fn matched(&self,last:i32)->bool {self.stage==3 && last>=self.threshold}
}

pub(crate) fn classify(rows:&[Vec<Contact>], a_len:usize,b_len:usize)->Option<&'static str> {
    let mut previous=None;
    let mut down=Turn::default();
    let mut up=Turn::default();
    let (mut rises,mut falls)=(0,0);
    let (mut af,mut al,mut bf,mut bl)=(None,None,None,None);
    for row in rows {
        for &c in row {
            // On a completed input only the two printed clues are intrinsic endpoints.
            if c.b!=0 && c.b+1!=b_len {
                if af.is_none_or(|i:Contact|c.a<i.a){af=Some(c);}
                if al.is_none_or(|i:Contact|c.a>i.a){al=Some(c);}
            }
            if c.a!=0 && c.a+1!=a_len {
                if bf.is_none_or(|i:Contact|c.b<i.b){bf=Some(c);}
                if bl.is_none_or(|i:Contact|c.b>i.b){bl=Some(c);}
            }
        }
        if let Some(last)=row.iter().map(|c|c.b as i32).max(){
            if let Some(prev)=previous {
                if prev!=last {
                    rises+=usize::from(last>prev);falls+=usize::from(last<prev);
                    down.advance(prev,last);up.advance(-prev,-last);
                }
            }
            previous=Some(last);
        }
    }
    if rises>0 && falls>0 && rises+falls>=3 && previous.is_some_and(|v|down.matched(v)||up.matched(-v)) {
        return Some("order");
    }
    let (af,al,bf,bl)=(af?,al?,bf?,bl?);
    if [af.b,al.b].iter().all(|&i|bf.b<i && i<bl.b) && [bf.a,bl.a].iter().all(|&i|af.a<i && i<al.a) {
        return Some("shared");
    }
    None
}

fn span(path:&[usize],from:usize,to:usize)->Vec<usize>{
    if from<=to {path[from..=to].to_vec()} else {path[to..=from].iter().rev().copied().collect()}
}

// Each path keeps its two ends and borrows a disjoint middle span from the other.
// Search contact pairs only; no DFS or enumeration of puzzle solutions.
fn alternative(p:&Puzzle,links:&[u8],a:&[usize],b:&[usize],rows:&[Vec<Contact>])->Option<Vec<u8>> {
    for (first,row) in rows.iter().enumerate() {
        if row.is_empty(){continue;}
        let (mut low,mut high)=(None,None);
        for later in &rows[first+1..] {
            for x in row {
                for y in later {
                    let (Some(lo),Some(hi))=(low,high) else {continue};
                    let lo:Contact=lo; let hi:Contact=hi;
                    if lo.b>=x.b.min(y.b) || hi.b<=x.b.max(y.b){continue;}
                    let kept=a[..=x.a].len()+a[y.a..].len()+x.b.abs_diff(y.b)+1
                        +b[..=lo.b].len()+b[hi.b..].len()+lo.a.abs_diff(hi.a)+1;
                    if kept>=a.len()+b.len(){continue;}
                    let mut result=links.to_vec();
                    for &cell in a.iter().chain(b){result[cell]=0;}
                    let new_a=[a[..=x.a].to_vec(),span(b,x.b,y.b),a[y.a..].to_vec()].concat();
                    let new_b=[b[..=lo.b].to_vec(),span(a,lo.a,hi.a),b[hi.b..].to_vec()].concat();
                    for path in [new_a,new_b] {
                        for pair in path.windows(2) {
                            let d=neighbors(pair[0],p.width,p.height).find(|&(_,n)|n==pair[1])?.0;
                            result[pair[0]]|=1<<d; result[pair[1]]|=1<<((d+2)%4);
                        }
                    }
                    if p.validate_solution(&result).is_ok(){return Some(result);}
                }
            }
            for &c in later{
                if low.is_none_or(|z:Contact|c.b<z.b){low=Some(c);}
                if high.is_none_or(|z:Contact|c.b>z.b){high=Some(c);}
            }
        }
    }
    None
}

impl Puzzle {
    /// Input must first pass parse_answer_json or validate_solution.
    pub(crate) fn contact_findings(&self, links:&[u8])->Vec<Finding>{
        let paths=paths(self,links);
        let mut positions=vec![None;links.len()];
        for (id,path) in paths.iter().enumerate(){for (i,&c) in path.iter().enumerate(){positions[c]=Some((id,i));}}
        let mut found=BTreeMap::new();
        for (id,a) in paths.iter().enumerate().skip(1){
            for backward in [false,true] {
                let mut by_other=BTreeMap::<usize,Vec<Vec<Contact>>>::new();
                for i in 0..a.len(){
                    let c=a[if backward{a.len()-1-i}else{i}];
                    for (_,n) in neighbors(c,self.width,self.height) {
                        if let Some((other,j))=positions[n]{
                            if id!=other {
                                by_other.entry(other).or_insert_with(||vec![Vec::new();a.len()])[i].push(Contact{a:i,b:j});
                            }
                        }
                    }
                }
                for (other,mut rows) in by_other {
                    let key=(id.min(other),id.max(other));
                    if found.get(&key).is_some_and(|f:&Finding|f.alternative.is_some()){continue;}
                    let b=&paths[other];
                    for reverse in [false,true]{
                        if reverse {for c in rows.iter_mut().flatten(){c.b=b.len()-1-c.b;}}
                        if let Some(reason)=classify(&rows,a.len(),b.len()){
                            let av=span(a,if backward{a.len()-1}else{0},if backward{0}else{a.len()-1});
                            let bv=span(b,if reverse{b.len()-1}else{0},if reverse{0}else{b.len()-1});
                            let witness=alternative(self,links,&av,&bv,&rows);
                            let contacts=rows.iter().flatten().map(|c|[av[c.a],bv[c.b]]).collect();
                            if witness.is_some() || !found.contains_key(&key){
                                found.insert(key,Finding{labels:[id as u16,other as u16],reason,contacts,alternative:witness});
                            }
                            if found[&key].alternative.is_some(){break;}
                        }
                    }
                }
            }
        }
        found.into_values().collect()
    }
    pub fn check_contact_json(&self,links:&[u8],values:&[u16])->Result<String,String>{
        self.validate_solution(links)?;
        if values.len()!=self.pairs{return Err("missing display labels".into());}
        let hits=self.contact_findings(links);
        let entries=hits.iter().map(|h|{
            let coords=|c:usize|format!("[{},{}]",c%self.width,c/self.width);
            let contacts=h.contacts.iter().map(|p|format!("[{},{}]",coords(p[0]),coords(p[1]))).collect::<Vec<_>>().join(",");
            let witness=h.alternative.as_ref().map(|a|self.answer_json(a)).unwrap_or_else(||"null".into());
            format!("{{\"labels\":[{},{}],\"reason\":\"{}\",\"contacts\":[{}],\"alternative\":{}}}",values[h.labels[0] as usize-1],values[h.labels[1] as usize-1],h.reason,contacts,witness)
        }).collect::<Vec<_>>().join(",");
        Ok(format!("{{\"status\":\"{}\",\"findings\":[{}]}}",if hits.is_empty(){"clear"}else{"matched"},entries))
    }
}
