//! Row-major Numberlink enumeration; see README.md for usage, DESIGN.md for architecture, and RULES.md for the shortcut normal form.
mod io;
mod contact_check;
pub use search::contact_period_totals;
mod search;
#[cfg(feature = "owner-stats")]
pub fn owner_counts() -> [u64; 5] { search::owner_counts() }
#[cfg(feature = "browser")]
pub use search::BrowserSearch;
#[cfg(feature = "stats")]
pub mod stats;
pub use search::cubes;
pub use search::{
    estimate_cube_progress, generate_cubes, solve_cube_budget, Cube, CubeOutcome, CubeProgress,
    CubeSplit,
};
pub use search::{
    solve, solve_query, solve_race, solve_race_query, solve_with, CandidateReport, Options,
    Outcome, RaceOutcome, SolutionQuery, RACE_EDGES,
};

/// Immutable, unpadded input. Clue values are dense pair numbers, zero is blank.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Puzzle {
    pub width: usize,
    pub height: usize,
    pub pairs: usize,
    pub cells: Vec<u16>,
}

impl Puzzle {
    pub fn parse(text: &str) -> Result<Self, String> {
        let rows: Vec<_> = text
            .lines()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .collect();
        if rows.len() < 3 || !rows[0].bytes().all(|b| b == b'-') {
            return Err("expected a dashed top frame, rows, and a dashed bottom frame".into());
        }
        let width = rows[0].len();
        let height = rows.len() - 2;
        if !(1..=64).contains(&width)
            || !(1..=64).contains(&height)
            || rows.last() != Some(&rows[0])
        {
            return Err("invalid frame or dimensions (maximum 64 by 64)".into());
        }
        let mut values = [0u16; 256];
        let mut counts = [0u16; 256];
        let mut pairs = 0;
        let mut cells = Vec::with_capacity(width * height);
        for row in &rows[1..rows.len() - 1] {
            if row.len() != width {
                return Err("inconsistent row width".into());
            }
            for b in row.bytes() {
                if b == b'.' {
                    cells.push(0);
                    continue;
                }
                if !b.is_ascii_alphanumeric() || b == b'0' {
                    return Err(format!("invalid cell character {:?}", b as char));
                }
                if values[b as usize] == 0 {
                    pairs += 1;
                    values[b as usize] = pairs;
                }
                counts[b as usize] += 1;
                cells.push(values[b as usize]);
            }
        }
        if pairs == 0 || counts.iter().any(|&n| n != 0 && n != 2) {
            return Err(
                "each clue character must occur exactly twice, with at least one pair".into(),
            );
        }
        Ok(Self {
            width,
            height,
            pairs: pairs as usize,
            cells,
        })
    }

    pub fn to_text(&self) -> String {
        let symbols = b"123456789abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ";
        let mut s = "-".repeat(self.width);
        s.push('\n');
        for row in self.cells.chunks(self.width) {
            for &v in row {
                s.push(if v == 0 {
                    '.'
                } else {
                    symbols[v as usize - 1] as char
                });
            }
            s.push('\n');
        }
        s.push_str(&"-".repeat(self.width));
        s.push('\n');
        s
    }

    fn transform_xy(&self, (x, y): (usize, usize), direction: u8) -> (usize, usize) {
        let x = if direction & 2 != 0 {
            self.width - 1 - x
        } else {
            x
        };
        let y = if direction & 4 != 0 {
            self.height - 1 - y
        } else {
            y
        };
        if direction & 1 != 0 {
            (y, x)
        } else {
            (x, y)
        }
    }

    /// H1: heuristic. Reflections act in original coordinates before transposition.
    pub fn transformed(&self, direction: u8) -> Self {
        assert!(direction < 8);
        let transpose = direction & 1 != 0;
        let (width, height) = if transpose {
            (self.height, self.width)
        } else {
            (self.width, self.height)
        };
        let mut cells = vec![0; width * height];
        for y in 0..self.height {
            for x in 0..self.width {
                let (tx, ty) = self.transform_xy((x, y), direction);
                cells[ty * width + tx] = self.cells[y * self.width + x];
            }
        }
        Self {
            width,
            height,
            pairs: self.pairs,
            cells,
        }
    }

    /// Sum of open pairs over row cuts, then sum of zero-based closing clue rows.
    pub fn frontier_width(&self, direction: u8) -> (u64, u64) {
        let p = self.transformed(direction);
        let mut first_rows = vec![None; p.pairs + 1];
        let (mut width, mut closing_rows) = (0, 0);
        for (c, &v) in p.cells.iter().enumerate() {
            if v == 0 {
                continue;
            }
            let row = (c / p.width) as u64;
            if let Some(first) = first_rows[v as usize] {
                // A pair crosses exactly one cut per row between its clues.
                width += row - first;
                closing_rows += row;
            } else {
                first_rows[v as usize] = Some(row);
            }
        }
        (width, closing_rows)
    }

    /// One direction per starting edge, with rows along the short side on non-square boards.
    ///
    /// Square boards race the four starting edges (top 0, left 1, bottom 4, right 3); the
    /// in-row order matters little there. On a non-square board the row-scan state is a row of
    /// the transformed board, so only the four directions whose rows run along the short side are
    /// kept (both short edges, both in-row orders).
    pub fn edge_directions(&self) -> [u8; 4] {
        use std::cmp::Ordering::*;
        match self.width.cmp(&self.height) {
            Equal => [0, 1, 4, 3],
            Greater => [1, 5, 3, 7],
            Less => [0, 2, 4, 6],
        }
    }

    /// Directions ordered by row length, frontier width, closing rows, then direction number.
    ///
    /// The row length (width of the transformed board) comes first: the row-scan state is one
    /// row, so on a non-square board the directions whose rows run along the short side go first.
    /// On a square board every direction has the same row length and the order is by width.
    pub fn directions_by_width(&self) -> [u8; 8] {
        let mut directions = [0, 1, 2, 3, 4, 5, 6, 7];
        let row = |d: u8| if d & 1 != 0 { self.height } else { self.width };
        directions.sort_by_cached_key(|&d| (row(d), self.frontier_width(d), d));
        directions
    }

    pub fn recommended_direction(&self) -> u8 {
        // H1: heuristic; the strict improvement keeps the earliest exact tie.
        let mut sx = 0;
        let mut sy = 0;
        for (c, &v) in self.cells.iter().enumerate() {
            if v != 0 {
                sx += c % self.width + 1;
                sy += c / self.width + 1;
            }
        }
        let mut best = (0, 0);
        let mut direction = 0;
        for k in 0..8 {
            let (a, b, sum, flip) = if k & 1 == 0 {
                (self.width, self.height, sy, k & 4 != 0)
            } else {
                (self.height, self.width, sx, k & 2 != 0)
            };
            if a > b
                || (!flip && sum > (b + 1) * self.pairs)
                || (flip && sum < (b + 1) * self.pairs)
            {
                continue;
            }
            let p = self.transformed(k);
            let mut seen = vec![0; self.pairs + 1];
            let (mut total, mut single, mut score, mut tie) = (0usize, 0usize, 0usize, 0usize);
            for &v in &p.cells[..p.width * (p.height / 2)] {
                if v != 0 {
                    total += 1;
                    seen[v as usize] += 1;
                    if seen[v as usize] == 1 {
                        single += 1;
                    } else {
                        single -= 1;
                    }
                }
                score += total;
                tie += single;
            }
            if (score, tie) > best {
                best = (score, tie);
                direction = k;
            }
        }
        direction
    }
}

#[cfg(test)]
mod input_tests {
    use super::*;
    #[test]
    fn input_validation() {
        assert!(Puzzle::parse("---\n1.1\n---\n").is_ok());
        assert!(Puzzle::parse("---\n1..\n---\n").is_err());
        assert!(Puzzle::parse("---\n101\n---\n").is_err());
    }
    #[test]
    fn h1_and_transforms() {
        let p = Puzzle::parse(include_str!("../reference/ex1.txt")).unwrap();
        assert_eq!(p.recommended_direction(), 6);
        let q = Puzzle::parse("---\n1..\n..1\n---\n").unwrap();
        for k in 0..8 {
            let t = q.transformed(k);
            assert_eq!(t.cells.iter().filter(|&&v| v != 0).count(), 2);
        }
        assert_eq!(q.transformed(1).width, 2);
        assert_eq!(q.transformed(6).cells, vec![1, 0, 0, 0, 0, 1]);
    }

    #[test]
    fn frontier_width_profiles() {
        let p = Puzzle::parse("----\n1..2\n.3.2\n13..\n----\n").unwrap();
        // Direction 0: open-pair counts [2, 2], closing rows [2, 1, 2].
        assert_eq!(p.frontier_width(0), (4, 5));
        // Direction 1: all pairs share a row, closing rows [0, 3, 1].
        assert_eq!(p.frontier_width(1), (0, 4));
        // Direction 3 reverses those rows: closing rows [3, 0, 2].
        assert_eq!(p.frontier_width(3), (0, 5));
        let row = Puzzle::parse("---\n1.1\n---\n").unwrap();
        assert_eq!(row.frontier_width(0), (0, 0));
        assert_eq!(row.frontier_width(1), (2, 2));
    }

    #[test]
    fn directions_by_width_order_and_ties() {
        let p = Puzzle::parse("----\n1..2\n.3.2\n13..\n----\n").unwrap();
        assert_eq!(p.directions_by_width(), [1, 5, 3, 7, 0, 2, 4, 6]);
        let symmetric = Puzzle::parse("--\n1.\n.1\n--\n").unwrap();
        for d in 0..8 {
            assert_eq!(symmetric.frontier_width(d), (1, 1));
        }
        assert_eq!(symmetric.directions_by_width(), [0, 1, 2, 3, 4, 5, 6, 7]);
        // 6x2: long rows have no open pairs, but short rows (transposed) still come first.
        let wide = Puzzle::parse("------\n1....1\n2....2\n------\n").unwrap();
        assert_eq!(wide.frontier_width(0).0, 0);
        assert_eq!(wide.frontier_width(1).0, 10);
        assert!(wide.directions_by_width()[..4].iter().all(|d| d & 1 == 1));
    }
}
