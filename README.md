# rowscan_dfs

A dependency-free Rust row-scan DFS solver for Numberlink. It connects equal
clues with non-intersecting simple paths and allows unused cells. By default it
counts the shortcut normal form defined in [RULES.md](RULES.md).
Canonical counts can depend on the scan direction, and the
optional diagonal shortcut can reduce them further.

See [DESIGN.md](DESIGN.md) for the architecture and
[BENCHMARKS.md](BENCHMARKS.md) for timings and validation.

## Build and test

Install a current stable Rust toolchain.

```sh
cargo build --release
cargo test --release
cargo clippy --release --all-targets --all-features -- -D warnings
```

The default build probes two-edge corners and selected three-edge cells whose
left and right neighbors are active endpoints of different pairs. Both use
one-ply lookahead in the current scan orientation. The default build also checks
entries from moved numbered ends as described below. The initial corner table is
off by default.

| Cargo flags | Lookahead rules |
| --- | --- |
| (default) | Two-edge corners, selected three-edge cells and the two-cell numbered-end entry check |
| `--no-default-features --features endpoint-corner-lookahead` | Two-edge corners and selected three-edge cells |
| `--features initial-corner-table` | Default lookahead, plus a root failure table for two-edge corners |
| `--no-default-features --features corner-lookahead` | Two-edge corners only |
| `--no-default-features` | Original propagation |

The endpoint entry check runs after ordinary and corner propagation settle. For a
numbered end with two exits, it rules out turns blocked at the next diagonal.
For an exit into an untouched blank, it checks the possible continuations. If
exactly one continuation remains, it checks the next cell as well. Reaching
the mate or a partially drawn anonymous line keeps the exit open. When only
one exit survives, the solver draws it and resumes propagation.

The raw edge/cell-constrained query uses ordinary degree propagation in every
configuration.

Tests include independent answer validation and deterministic randomized checks
across all eight directions, pruning options, memo settings, parallel searches,
and direction races.

## Input and CLI

```sh
./target/release/rowscan_dfs reference/ex1.txt
./target/release/rowscan_dfs --direction 6 --answer --answer-json reference/ex3.txt
./target/release/rowscan_dfs --threads 8 --log reference/p7933.txt
./target/release/rowscan_dfs --all-directions reference/ex1.txt
./target/release/rowscan_dfs --race 1 --threads 8 reference/p2592.txt
./target/release/rowscan_dfs --answer 'p?numlin/3/1/1g1'
```

Text input has a dashed top and bottom frame of the same width, with one
character per cell between them. `.` is blank; `1`–`9`, `a`–`z`, and `A`–`Z`
denote clue values 1–61. Each used clue character must occur exactly twice,
with at least one pair. For example:

```text
---
1.1
---
```

The CLI also accepts `https://puzz.link/p?numlin/W/H/HINTS` URLs and their bare
`p?numlin/...` form. URL hints use hexadecimal labels, `-xx` and `+xxx` extended
labels, and `g`–`z` runs of 1–20 blank cells. Up to 254 pairs are supported.
Width and height must each be 1–64. Example puzzles in `reference/` are also
used by the tests.

Defaults are **`--cut 25 --memo 26 --threads 1`**, diagonal shortcut off, and
a scan direction chosen automatically by the clue-position heuristic.
`--cut 0 --memo 0` disables cut checks and memoization.

| Option | Behavior |
|---|---|
| `--direction K` | Select transform 0–7: bit 0 transposes, bit 1 reflects original x, bit 2 reflects original y. Reflections precede transposition. Answers return to the original orientation. |
| `--all-directions` | Run all eight directions sequentially; mutually exclusive with `--direction`. |
| `--cut N` | Check row/column cut capacity at zero-based scan columns 0, N, 2N, …; 0 disables. Preserves counts. |
| `--memo BITS` | Cache exhausted failed subtrees in 2^BITS 8-byte slots; 0 disables; range 0–28. Default 26 = 512 MiB; 28 = 2 GiB. Workers in one direction share a table. |
| `--diag-shortcut` | Enable stricter diagonal canonicalization. Preserves existence and first-solution empty-cell semantics; counts may decrease. |
| `--threads N` | Use 1–256 threads with cooperative work stealing; default 1. |
| `--race B` | Probe eight directions by default and continue the selected state. B=1 adapts from 10,000 to 10,000,000 steps per direction; B>1 is a fixed cap. Explicit direction options bypass racing. |
| `--race-candidates N` | Race only the first N directions ordered by row length (short-side rows first), then the sum of open pairs over row cuts, then the sum of closing clue rows, then direction number. Range 0–8; default 0 races all eight in direction-number order. `edges` races one direction per starting edge: on a square board top 0, left 1, bottom 4, right 3; on a non-square board the four directions whose rows run along the short side. Requires `--race B`; the recommended direction is not added automatically. |
| `--answer` | Print original numeric clues and box-drawing links for the first solution. |
| `--answer-json` | Print `{"width":W,"height":H,"links":[...]}` in the original orientation. |
| `--max-solutions N` | Stop on the Nth solution, for N ≥ 1. Print `complete: false` on early stop and `complete: true` on exhaustion. |
| `--known-solution FILE` | Read one answer JSON object. Stop on a solution with a different edge set and report `different`. The answer flags print the differing witness when found. |
| `--forbid-edge x1,y1,x2,y2` | Exclude the undirected edge between two orthogonally adjacent cells. Repeat to forbid more edges. |
| `--require-used x,y` | Require a path to use this cell. A clue is always used. Repeat to require more cells. |
| `--log` | Write per-steal and per-worker records to stderr. |
| `--stats` | Print event counters; requires a build with `--features stats`. |
| `--cubes M` | Split into at least M live subproblems if the frontier permits; requires `--cube-json`. M must be positive. |
| `--cube-json FILE` | Write the SAT cube JSON described below. |
| `--cube-probes P` | Estimate cube weights with P deterministic random probes per cube; default 0. Requires cube mode. |
| `-h`, `--help` | Show usage and defaults. |

Build with `--features initial-rim` to draw provable crossings before the first
search step. This also works with a fixed direction. When distinct numbered
paths need every cell of a straight cut to the rim, the solver draws both
perpendicular edges at each ordinary cell in the cut. Possible owners are
narrowed during this initial deduction. For example, on the 25×25 perimeter
puzzle the leftmost cell of row 17 must carry line 1 vertically. Its reserved
slot can then help prove another crossing. The board retains the drawn edges;
new anonymous segments acquire a number through ordinary propagation.

Use `--features initial-rim,race-rim` to combine initial crossings with the
sampled check below. The two features can be measured independently.

Build with `cargo build --release --features rim-owners` to enable both rules
and keep proven owners during search. At startup, a slot with one possible
owner is reserved for that number. During a race check, if the missing paths
exactly fill the remaining slots, their order along the rim fixes their order
along the ray. The solver reserves those cells and draws their perpendicular
edges. Assigning a reserved cell to another number or marking it unused rejects
the branch. Backtracking restores the previous reservations.

### Optional fragment-aware cuts

Build with `cargo build --release --features race-cut` and use `--race 1`
with a nonzero cut interval. This feature is independent of `race-rim`.
Use `--features rim-owners,race-cut` to combine them. Fixed-direction runs,
constrained searches and `--diag-shortcut` retain the ordinary cut rule.

During the first 10,000 steps per direction, one in eight successful cut
checks also tests a stronger bound without changing the board. Only samples
from the winner count. At least five hits and a hit rate of 1% or more
enable the rule for the continuation, including work donated to other workers.
The library reports sampled checks, hits and eligibility in `RaceOutcome::cut_probe`.
Repeated checks count separately. A winner may already have finished during the race.

An anonymous path must eventually belong to one pair. Even if it crosses
a row or column boundary repeatedly, it can supply only one odd crossing,
and only when its tips are on opposite sides. A shortage rejects the branch.
When demand exactly fills the available crossings, every undecided edge
across that boundary must be drawn. Either deduction counts as one hit
per sampled check. Steps can change after the race.

### Optional rim probe

Build with `cargo build --release --features race-rim` to sample an additional
perimeter rule during a native direction race, for example
`rowscan_dfs --race 1 --threads 8 reference/ex3.txt`. The probe checks the
first eligible position and then every 400 eligible visits in each candidate.
It considers straight rays of up to five cells between a numbered endpoint
and the edge of the board. If alternating rim contacts require more lines to
cross a ray than can fit, the position fails. When each cell must carry a
different crossing line, the solver draws the missing perpendicular edges.

The CLI reports the total sampled positions and hits across the directions
and rounds that ran. One hit means a new edge or a contradiction in a sampled
position. With `rim-owners`, a new reservation also counts as a hit.
Any hit qualifies the rule for the winning direction's continuation,
including work donated to other threads. With zero hits the continuation skips
the rule. Direction selection still uses the normal progress estimate.
Fixed-direction searches and searches with explicit wiring constraints skip
the probe. Short probe budgets can miss rare hits.

For regression testing, run `cargo test --release` and the feature configurations `initial-rim`, `race-rim`,
`initial-rim,race-rim` and `rim-owners` using `cargo test --release --features FEATURES`. The feature tests exercise a
saturated slot, an impossible crossing, a repeated check, and qualification
by a losing candidate. To benchmark a larger case explicitly, enable the
feature and run `--race 1 --threads 8 --cut 25 --memo 26 --max-solutions 2`
on the [25×25 perimeter puzzle](https://puzz.link/p?numlin/25/25/ra1zp9zm3zhbn5jandj7uczznelbzzieldyczg8w6zzx7zu2i9zzzx6zu8m4p5zzzm3124t).
Record probe checks, hits, selected direction and total elapsed time.

Direction racing retains up to eight separate memo tables, so its nominal table
memory can reach 4 GiB at the default memo setting. Losing tables are released
before continuation. Use a smaller `--memo` value when memory is limited.

## Output

Normal stdout reports `recommended direction`, selected `direction`, `steps`,
`solutions`, `first-solution-has-empty` (`yes`, `no`, or `n/a`), and `elapsed`
in seconds. A step is an attempted branch alternative, including immediate
rejection, or a failed cut check. Initial propagation solutions take zero steps.
Elapsed includes initialization and memo allocation/release, excluding process
startup. Memo-enabled runs also print `memo hits`, `memo stores`, and `memo slots`.

Parallel runs add `threads`, `steals`, `cpu` (summed worker busy wall seconds,
including donation and excluding idle waits), and `clone` (summed board clone
seconds). With memo off, summed steps equal serial steps. With memo on,
scheduling can change hits and steps. The first parallel answer is the first
published by any worker and may differ from serial order.

Race output adds each candidate's steps, progress, estimated total work and
completion status, plus `race budget`, `race steps`, `race elapsed` and
`total elapsed`. Normal `steps` includes the winner's probe once; `race steps`
includes every probe. `elapsed` measures continuation; `total elapsed` includes
probing and continuation. Total branch work is
`steps + race steps - winner_probe_steps`.

Answers are captured during search without rerunning it. No answer is printed
when there is no solution. JSON `links` is a row-major array of one mask per
cell: up=1, right=2, down=4, left=8; 0 means unused. Both answer flags may be used
together. Invalid arguments or input produce an error on stderr and exit code 2.

## Checking uniqueness

Use a cap of two to distinguish zero, one, and at least two canonical solutions
in the selected direction. Each direction in a race has its own count. Parallel
workers continuing the winning direction share its remaining allowance.
`--all-directions` evaluates the query separately for each direction.
The four query options apply to native solving commands. Cube export uses
the split and probe options below.

```sh
solver=./target/release/rowscan_dfs
"$solver" --max-solutions 2 reference/ex1.txt
"$solver" --max-solutions 1 --answer-json reference/ex1.txt | sed -n '/^{/p' > known.json
"$solver" --known-solution known.json --answer-json reference/ex1.txt
```

`solutions` counts every accepted solution seen, including the supplied one
if encountered. `different: true` identifies a witness. On exhaustion,
`different: false` means every canonical solution in this scan agrees with
the known answer. A noncanonical input can have a differing canonical sibling.
With both options, finding the known answer first at a cap of one gives
`complete: false` and `different: unknown`. The first solution's empty-cell
indicator always describes the first accepted solution.
Reaching the cap at the root or on the last leaf also reports `complete: false`.
In a race a candidate marked `(finished)` has either exhausted its direction
or satisfied a stopping condition.

Constraint coordinates are zero-based `(x,y)` on the original board, starting
at the top left. All supplied constraints apply together. A constrained search
enumerates raw paths with unused cells allowed. It keeps degree, connectivity
and cut checks and disables shortcut restrictions and frontier memoization.
An exhausted count of zero proves that no legal routing meets the constraints.
On the following board, forbidding the direct edge leaves one path through both
cells of the second row.

```sh
"$solver" --forbid-edge 0,0,1,0 --require-used 0,1 --answer-json 'p?numlin/2/2/11h'
```

For a child made by moving a clue one cell, an edge or cell query can reduce a
uniqueness check to a single existence test. The parent condition and both
edits are described in [RULES.md](RULES.md#uniqueness-queries).

## Library API and counters

```rust
use rowscan_dfs::{solve, solve_race, solve_with, Options, Puzzle};

let puzzle = Puzzle::parse("---\n1.1\n---\n").unwrap();
let direction = puzzle.recommended_direction();
let default_result = solve(&puzzle, direction);
let plain_result = solve_with(&puzzle, direction, &Options::none());
let raced = solve_race(&puzzle, 1, &Options { memo_bits: 16, ..Options::default() });
assert_eq!(default_result.solutions, plain_result.solutions);
assert!(raced.outcome.solutions > 0);
```

`solve` uses `Options::default()`. `solve_with` accepts `cut`, `memo_bits`,
`diag_shortcut`, `threads`, and `log`. `solve_race` takes a positive budget and
returns a `RaceOutcome` containing the selected `Outcome`, candidate reports,
budget, total probe steps, and probe/continuation/total seconds. Fixed-direction
calls require a direction in 0–7.
`Options::race_candidates` (default 0) limits `solve_race` to the first N entries
of `Puzzle::directions_by_width()`, which orders directions by row length (rows
along the short side first on non-square boards), then by
`Puzzle::frontier_width(direction)`: the sum of open pairs over row cuts and the
sum of zero-based closing clue rows. `RACE_EDGES` races
`Puzzle::edge_directions()` instead.

`Puzzle::from_url` returns a puzzle with dense pair IDs;
`Puzzle::decode_url` also returns the original numeric labels indexed by dense
ID minus one. `Puzzle::parse` assigns dense IDs in first-occurrence order.
`Outcome` owns its first solution's original-orientation masks and contains
steps, contradictions, solution count, empty-cell classification, memo and
parallel counters. Both first-solution fields are `None` when no solution exists.
`Puzzle::answer_text` accepts masks and a numeric value map; `answer_json` accepts
masks. `Puzzle::to_text` supports at most 61 pairs, matching the text alphabet.
The `browser` feature adds the single-worker resumable `BrowserSearch` API.
`generate_cubes` and `CubeSplit::to_json` expose cube splitting to library users.

`solve_query` and `solve_race_query` accept an additional `&SolutionQuery` and
return a `Result`. Build `known_solution` from a previous `first_solution` or
from `Puzzle::parse_answer_json`. The selected `Outcome` contains `complete`,
the original `first_solution`, and the optional `different_solution` witness.

```rust
use rowscan_dfs::{solve_query, Options, Puzzle, SolutionQuery};

let puzzle = Puzzle::parse("--\n11\n..\n--").unwrap();
let query = SolutionQuery {
    max_solutions: Some(2),
    forbid_edges: vec![((0, 0), (1, 0))],
    require_used: vec![(0, 1)],
    ..SolutionQuery::default()
};
let result = solve_query(&puzzle, 0, &Options::default(), &query).unwrap();
assert!(result.complete);
assert_eq!(result.solutions, 1);
```

Optional event counters compile out of the default build:

```sh
cargo build --release --features stats
./target/release/rowscan_dfs --stats --direction 6 reference/ex3.txt
```

`stats` rows contain rule family, entry mask/direction, contradictions, forced
undirected Lines/NoLines and evaluations. Branch edges are excluded; nested
calls restore attribution. `counter` rows report walks, contour visits,
worklist pops, label writes, trail entries and peak trail length. Cut capacity
updates/undo records are zero because capacities are recomputed at checks.
Work counters include propagation inside one-ply trials. Per-rule contradiction
counts and failure-site counts record failures returned to the search. Root
corner probes run on a separate scratch board with independent counters.
`detail` is a non-additive walker summary; `failure` identifies the originating
rule/site. Parallel counters sum across workers, except trail peak which takes
the maximum. Solution exhaustion is not a contradiction.

## WebAssembly

The separate `rowscan_dfs-wasm` crate builds `dfs_solver.js` and
`dfs_solver.wasm` with the JSON interface below. Install Rust's Emscripten
target, an Emscripten SDK, Python 3 and Node.js. `emcc` must be on PATH, or the
build script can source `~/emsdk/emsdk_env.sh`.

```sh
rustup target add wasm32-unknown-emscripten
cargo fetch --manifest-path wasm/Cargo.toml --target wasm32-unknown-emscripten
./wasm/build.sh
cargo test --manifest-path wasm/Cargo.toml --release
node --test wasm/tests/contract.mjs
```

Run these commands from the repository root. The script uses a local `.cache/`
and cached Cargo dependencies, so fetch dependencies before building. Outputs
are `wasm/target/wasm32-unknown-emscripten/release/deps/dfs_solver.{js,wasm}`.

| JavaScript export | Arguments and result |
|---|---|
| `_dfs_prepare` | `(url_ptr, url_len, options_ptr, options_len)` → metadata reply pointer. |
| `_dfs_solve` | Same arguments → search reply pointer. |
| `_dfs_resume` | No arguments → reply pointer after exhausting saved search, subject to `max`. |
| `_dfs_resume_budget` | `(additional: u32)` → reply pointer after at most that many more branch steps (0 exhausts); an unfinished search stays saved, so callers can poll `progress` / `est_total` between slices. |
| `_malloc`, `_free` | Allocate and free caller-owned input buffers. |

Inputs are UTF-8 URL and options-JSON buffers with byte lengths. Replies point
to a little-endian u32 byte length followed by UTF-8 JSON, owned by the module
and valid until the next ABI call. Free only input allocations. Refresh
`HEAPU8` after calls because memory can grow. Errors return `{"error":"..."}`.

Options are `direction` (0–7, -1/`"recommended"`, or `"race"`), `cut` (default
25), `memo_bits` (0–27, default **24 = 128 MiB**), `diag_shortcut` (default
false), `race_budget` and `max` (both default 0). Zero `max` means unlimited.
A numeric direction with zero budget runs to completion; a positive budget
pauses after that many steps. Budget 1 expands to `2 * (width * height)^2`.
Direct `"race"` calls probe directions sequentially, retain the best state,
and exhaust it immediately if the budget was zero. Browser workers are single
threaded; a scheduler can race independent workers.

Prepare replies include `width`, `height`, `pairs`, `recommended`, and
`value_map`; `value_map[n-1]` preserves original numeric labels in increasing
order. Solve/resume replies include dimensions, recommendation, value map,
selected `direction`, cumulative `steps`, `solutions`, `memo_hits`,
`memo_stores`, `memo_slots`, `elapsed_ms`, `progress`, `finished`, `race_budget`,
and `est_total` (`null` at zero progress). `answer` is null or contains dimensions,
original-orientation `links`, and `has_empty`. Empty-cell classification is also
returned as both `first_has_empty` and `first_solution_has_empty`.
Compute time excludes scheduler waits. A valid new solve replaces saved state;
resume consumes it without replaying the probe. A second resume returns an error.

## SAT cube export

```sh
./target/release/rowscan_dfs --cubes 64 --cube-json /tmp/ex3-cubes.json reference/ex3.txt
```

A compatible SAT cube-and-conquer driver can import it. Cube mode uses direction
**0**, rejects other directions, race and all-directions, and splits the
shallowest decision node first in stable branch order with propagation and cut
checks. Memo and threads are ignored; cut 0 selects interval 25. An exhausted
frontier can have fewer than M cubes, including zero.

The JSON object has these fields:

| Field | Meaning |
|---|---|
| `width`, `height`, `direction` | Input dimensions and fixed direction 0. |
| `cubes` | Array of disjoint unfinished subproblems. |
| `solutions_while_splitting` | Completed solutions removed from the frontier; add this count to the sum of cube results. |
| `steps`, `elapsed_ms` | Split branch work and elapsed milliseconds. |

Each cube is `{"edges":[[y,x,line],...],"next":N,"weight":W}`. Every decided
interior edge is listed once; `line` is a Boolean (`true` = Line, `false` =
NoLine). Coordinates use a `(2*height-1)` by `(2*width-1)` edge grid: cells are
at even/even coordinates, horizontal edges at even/odd, and vertical edges at
odd/even. Exterior edges are implicit NoLine. `next` is the zero-based row-major
index of the next scan decision; cells before it have decided outgoing edges.
`weight` is 0 without probes. `--cube-probes P` uses deterministic random paths
and the Knuth estimator; probe work is included in elapsed time and excluded
from split steps. Consumers must use the same orientation and canonical rules
to reproduce the solver's counts.

## License

MIT licensed, **Copyright (c) 2026 wand125**; see [LICENSE](LICENSE).
Serialization dependencies in `wasm/` retain their own licenses.

### Resuming SAT cubes

`rowscan_dfs::cubes::split_cube(&puzzle, &cube, minimum)` returns a disjoint
frontier and the number of solutions completed outside that frontier.
`estimate_cube_size(&puzzle, &cube, probes, seed)` estimates the remaining tree
with deterministic Knuth probes; inconsistent cubes estimate to zero. The
`*_with_options` variants use the same cut/diagonal settings as generation.
`Cube::to_fixed_edges()` converts edge-grid coordinates into
`(horizontal, row, column, line)` SAT tuples. Earlier cells must have both outgoing
edges decided before `next`; malformed prefixes are rejected as inconsistent.

These APIs scan the puzzle as supplied. Transform it first to choose a direction.
The SAT driver's clockwise-rotation numbering maps to rowscan directions
`[0, 5, 6, 3, 2, 7, 4, 1]`. Run the optional external reference check with
`cargo test --release --manifest-path tools/transform-check/Cargo.toml` from this
crate. That isolated harness uses the sibling original solver as a dev dependency;
the library itself remains dependency-free.


## Checking an intended wiring

A completed Numberlink save from PuzPre (ぱずぷれ) already contains both the
clues and the wiring. Save as a pzprv3 text file and check it directly:

```sh
rowscan_dfs --check-contact-order reference/contact-order-answer.pzpr
```

For a differing-answer search, use `--known-solution SAVE.pzpr PUZZLE`;
the saved clues must match the supplied puzzle. Alternatively, supply the puzzle **and a completed wiring** in the JSON format printed by
`--answer-json` (width, height and row-major links). For example:

```sh
rowscan_dfs --check-contact-order reference/contact-order-answer.json 'p?numlin/4/4/j2j12j1'
```

This validates the wiring and checks how pairs of differently numbered paths
touch, without running DFS. A finding identifies the two labels and contact
cells. A non-null `alternative` is a validated rewiring with more empty cells.
A clear report only means this check found no matching pair. For a general
alternative-solution search, use `--known-solution`.

During enumeration, use `--contact-period 400 --contact-recover` to check
numbered arms on partial boards. After a rejection, DFS backtracks and checks
the same pair on the next eligible board. Once that pair passes, the usual
interval resumes. Both options are off by default. A wiring that reaches
completion is returned without a further contact-order check.
