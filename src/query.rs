//! Native solution queries. Coordinates and witness masks always refer to the input board.
use super::*;

/// Optional stopping conditions and conjunctive constraints for a native solve.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SolutionQuery {
    /// Minimum step interval between partial-board contact checks (zero disables them).
    pub contact_period: u64,
    pub contact_recover: bool,
    pub max_solutions: Option<u64>,
    /// A valid solution in the format returned by `Puzzle::parse_answer_json`.
    pub known_solution: Option<Vec<u8>>,
    /// Undirected adjacent endpoints, each a zero-based (x, y).
    pub forbid_edges: Vec<((usize, usize), (usize, usize))>,
    pub require_used: Vec<(usize, usize)>,
}

impl SolutionQuery {
    pub fn is_empty(&self) -> bool {
        self.contact_period == 0 && self.max_solutions.is_none() && self.known_solution.is_none() && !self.constrained()
    }

    fn constrained(&self) -> bool {
        !self.forbid_edges.is_empty() || !self.require_used.is_empty()
    }

    /// Check coordinates, the limit, and the topology of the supplied answer.
    pub fn validate(&self, p: &Puzzle) -> Result<(), String> {
        if self.contact_period != 0 && self.known_solution.is_some() {
            return Err("known-solution reports alternative wirings; use the unfiltered query".into());
        }
        if self.max_solutions == Some(0) {
            return Err("max-solutions must be a positive integer".into());
        }
        let check = |(x, y)| {
            if x < p.width && y < p.height {
                Ok(())
            } else {
                Err(format!(
                    "cell ({x},{y}) is outside the {}x{} board",
                    p.width, p.height
                ))
            }
        };
        for &(a, b) in &self.forbid_edges {
            check(a)?;
            check(b)?;
            if a.0.abs_diff(b.0) + a.1.abs_diff(b.1) != 1 {
                return Err("forbid-edge endpoints must be orthogonally adjacent".into());
            }
        }
        for &cell in &self.require_used {
            check(cell)?;
        }
        if let Some(known) = &self.known_solution {
            p.validate_solution(known)?;
        }
        Ok(())
    }

    pub(super) fn at_limit(&self, solutions: u64) -> bool {
        self.max_solutions.is_some_and(|max| solutions >= max)
    }

    /// Called only after D4 accepted and counted a leaf.
    pub(super) fn witness<C: CutState>(
        &self,
        board: &Board<C>,
        original: &Puzzle,
        out: &Outcome,
    ) -> Option<Vec<u8>> {
        let known = self.known_solution.as_ref()?;
        if out.solutions == 1 {
            let links = out.first_solution.as_ref().unwrap();
            (links != known).then(|| links.clone())
        } else {
            let links = board.original_solution(out.direction, original);
            (links != *known).then_some(links)
        }
    }
}

/// Only constrained boards allocate a required-cell mask. Donations share it.
#[derive(Clone)]
struct Constrained<C> {
    cut: C,
    required: Arc<[bool]>,
}

impl<C: CutState> CutState for Constrained<C> {
    const CONSTRAINED: bool = true;
    const ENABLED: bool = C::ENABLED;
    fn new(p: &Puzzle) -> Self {
        Self {
            cut: C::new(p),
            required: vec![false; (p.width + 2) * (p.height + 2)].into(),
        }
    }
    fn required(&self) -> &[bool] {
        &self.required
    }
    fn required_mut(&mut self) -> &mut [bool] {
        Arc::get_mut(&mut self.required).unwrap()
    }
    fn data(&self) -> &CutCapacity {
        self.cut.data()
    }
    fn data_mut(&mut self) -> &mut CutCapacity {
        self.cut.data_mut()
    }
}

impl<C: CutState> Board<C> {
    pub(super) fn apply_constraints(&mut self, p: &Puzzle, direction: u8, query: &SolutionQuery) {
        let stride = self.shared.stride;
        let padded = |cell| {
            let (x, y) = p.transform_xy(cell, direction);
            (y + 1) * stride + x + 1
        };
        let required = self.pruning.required_mut();
        for &cell in &query.require_used {
            required[padded(cell)] = true;
        }
        for &(a, b) in &query.forbid_edges {
            let (a, b) = (padded(a), padded(b));
            self.set_noline(a.min(b), if a.abs_diff(b) == 1 { R } else { D });
        }
    }

    pub(super) fn required_cells_used(&self) -> bool {
        self.pruning
            .required()
            .iter()
            .zip(&self.edge)
            .all(|(&required, e)| !required || e & 15 != 0)
    }

    pub(super) fn constrained_zero_cell(&mut self, c: usize) {
        let free = self.free(c);
        // C1/C2: a used blank needs two exits. Two labelled neighbors can
        // be its only neighbors on the path only if they are active mates.
        let mut possible = false;
        for a in 0..4 {
            if free & bit(a) == 0 {
                continue;
            }
            let va = self.state(self.neighbor(c, a));
            for b in a + 1..4 {
                if free & bit(b) != 0 {
                    let vb = self.state(self.neighbor(c, b));
                    possible |= va == 0 || vb == 0 || (active(va) && vb == (va ^ 256));
                }
            }
        }
        if !possible {
            self.make_unused(c);
        } else if self.pruning.required()[c] && count4(free) == 2 {
            for d in 0..4 {
                if free & bit(d) != 0 {
                    self.set_line(c, d);
                }
            }
        }
    }
}

// Select the board and the propagation loop before either a fixed-direction
// search or a race starts. A constrained proof uses no shortcut or hash memo.
macro_rules! dispatch_query {
    ($run:ident, $p:ident, $arg:ident, $o:ident, $q:ident) => {{
        if $q.constrained() {
            let options = Options {
                memo_bits: 0,
                diag_shortcut: false,
                ..*$o
            };
            if options.cut == 0 {
                $run::<Constrained<NoCut>, false>($p, $arg, &options, $q)
            } else {
                $run::<Constrained<CutCapacity>, false>($p, $arg, &options, $q)
            }
        } else {
            match ($p.pairs > 63, $o.cut != 0, $o.diag_shortcut) {
                (false, false, false) => $run::<NoCut, false>($p, $arg, $o, $q),
                (false, false, true) => $run::<NoCut, true>($p, $arg, $o, $q),
                (false, true, false) => $run::<CutCapacity, false>($p, $arg, $o, $q),
                (false, true, true) => $run::<CutCapacity, true>($p, $arg, $o, $q),
                (true, false, false) => $run::<wide::Many<NoCut>, false>($p, $arg, $o, $q),
                (true, false, true) => $run::<wide::Many<NoCut>, true>($p, $arg, $o, $q),
                (true, true, false) => $run::<wide::Many<CutCapacity>, false>($p, $arg, $o, $q),
                (true, true, true) => $run::<wide::Many<CutCapacity>, true>($p, $arg, $o, $q),
            }
        }
    }};
}

fn fixed<C: CutState + Send, const DIAG: bool>(
    p: &Puzzle,
    direction: u8,
    options: &Options,
    query: &SolutionQuery,
) -> Outcome {
    let candidate = race::Candidate::<C>::for_query(p, direction, options, query);
    if options.threads > 1 {
        parallel::resume_with::<C, DIAG, true>(candidate, p, options, query)
    } else {
        candidate
            .run_probe::<DIAG, true>(u64::MAX, p, query, None)
            .into_outcome()
    }
}

fn raced<C: CutState + Send, const DIAG: bool>(
    p: &Puzzle,
    budget: u64,
    options: &Options,
    query: &SolutionQuery,
) -> RaceOutcome {
    race::run_with::<C, DIAG, true>(p, budget, options, None, query)
}

/// Solve one direction, stopping on a cap or a differing witness. With any
/// cell or edge constraint, enumerate valid raw paths satisfying all constraints.
pub fn solve_query(
    p: &Puzzle,
    direction: u8,
    options: &Options,
    query: &SolutionQuery,
) -> Result<Outcome, String> {
    if query.is_empty() {
        return Ok(solve_with(p, direction, options));
    }
    assert!(direction < 8);
    validate_search(p, options);
    query.validate(p)?;
    Ok(dispatch_query!(fixed, p, direction, options, query))
}

/// Race independent directions for the same query, then continue the selected state.
pub fn solve_race_query(
    p: &Puzzle,
    budget: u64,
    options: &Options,
    query: &SolutionQuery,
) -> Result<RaceOutcome, String> {
    if query.is_empty() {
        return Ok(solve_race(p, budget, options));
    }
    race::validate_race(p, budget, options);
    query.validate(p)?;
    Ok(dispatch_query!(raced, p, budget, options, query))
}
