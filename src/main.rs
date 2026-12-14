use rowscan_dfs::{solve_query, solve_race_query, Options, Puzzle, SolutionQuery};
use std::{env, fs, process, time::Instant};

const USAGE: &str = "rowscan_dfs [--stats] [--threads N] [--log] [--race B] [--race-candidates N] [--direction K|--all-directions] [--cut N] [--memo BITS] [--diag-shortcut] [--max-solutions N] [--known-solution FILE] [--contact-period N] [--contact-recover] [--forbid-edge x1,y1,x2,y2] [--require-used x,y] [--answer] [--answer-json] FILE|URL\n       rowscan_dfs --check-contact-order SAVE.pzpr | --check-contact-order ANSWER FILE|URL";

fn coordinates<const N: usize>(value: &str, option: &str) -> Result<[usize; N], String> {
    let error = || format!("{option} expects {N} comma-separated nonnegative coordinates");
    let mut parts = value.split(',');
    let mut result = [0; N];
    for coordinate in &mut result {
        *coordinate = parts
            .next()
            .ok_or_else(error)?
            .parse()
            .map_err(|_| error())?;
    }
    if parts.next().is_some() {
        return Err(error());
    }
    Ok(result)
}

fn run() -> Result<(), String> {
    let argv:Vec<_>=env::args().skip(1).collect();
    let check_only=argv.first().is_some_and(|s|s=="--check-contact-order");
    if check_only && argv.len() == 2 {
        let path = &argv[1];
        let text = fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
        let (puzzle, values, links) = Puzzle::decode_pzpr_answer(&text)
            .map_err(|e| format!("{path}: {e}; for answer JSON also supply the puzzle"))?;
        println!("{}", puzzle.check_contact_json(&links, &values)?);
        return Ok(());
    }
    if check_only && argv.len()!=3 {
        return Err("usage: rowscan_dfs --check-contact-order SAVE.pzpr or --check-contact-order ANSWER PUZZLE".into());
    }
    let mut args = argv.into_iter();
    let mut direction = None;
    let mut all = false;
    let mut race = None;
    let mut race_candidates_set = false;
    let mut stats = false;
    let mut answer = false;
    let mut answer_json = false;
    let mut cubes = None;
    let mut cube_json = None;
    let mut cube_probes = 0usize;
    let mut file = None;
    let mut options = Options::default();
    let mut query = SolutionQuery::default();
    let mut known_file = None;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--max-solutions" => {
                let max = args
                    .next()
                    .ok_or("missing solution limit")?
                    .parse::<u64>()
                    .map_err(|_| "max-solutions must be a positive integer")?;
                if max == 0 {
                    return Err("max-solutions must be a positive integer".into());
                }
                query.max_solutions = Some(max);
            }
            "--contact-period" => {
                query.contact_period=args.next().ok_or("missing contact period")?.parse().map_err(|_|"invalid contact period")?;
            }
            "--contact-recover" => query.contact_recover=true,
            "--check-contact-order" if check_only => known_file=Some(args.next().unwrap()),
            "--known-solution" => {
                known_file = Some(args.next().ok_or("missing known solution file")?)
            }
            "--forbid-edge" => {
                let [x1, y1, x2, y2] =
                    coordinates(&args.next().ok_or("missing forbidden edge")?, &arg)?;
                query.forbid_edges.push(((x1, y1), (x2, y2)));
            }
            "--require-used" => {
                let [x, y] = coordinates(&args.next().ok_or("missing required cell")?, &arg)?;
                query.require_used.push((x, y));
            }
            "--cubes" => {
                let n = args
                    .next()
                    .ok_or("missing cube count")?
                    .parse::<usize>()
                    .map_err(|_| "cube count must be positive")?;
                if n == 0 {
                    return Err("cube count must be positive".into());
                }
                cubes = Some(n);
            }
            "--cube-json" => cube_json = Some(args.next().ok_or("missing cube JSON path")?),
            "--cube-probes" => {
                cube_probes = args
                    .next()
                    .ok_or("missing probe count")?
                    .parse()
                    .map_err(|_| "probe count must be nonnegative")?
            }
            "--race" => {
                let budget = args
                    .next()
                    .ok_or("missing race budget")?
                    .parse::<u64>()
                    .map_err(|_| "race budget must be a positive integer")?;
                if budget == 0 {
                    return Err("race budget must be a positive integer".into());
                }
                race = Some(budget);
            }
            "--race-candidates" => {
                let value = args.next().ok_or("missing race candidate count")?;
                options.race_candidates = if value == "edges" {
                    rowscan_dfs::RACE_EDGES
                } else {
                    let n: usize = value
                        .parse()
                        .map_err(|_| "race candidates must be 0..=8 or edges")?;
                    if n > 8 {
                        return Err("race candidates must be 0..=8 or edges".into());
                    }
                    n
                };
                race_candidates_set = true;
            }
            "--threads" => {
                options.threads = args
                    .next()
                    .ok_or("missing thread count")?
                    .parse()
                    .map_err(|_| "threads must be 1..=256")?;
                if !(1..=256).contains(&options.threads) {
                    return Err("threads must be 1..=256".into());
                }
            }
            "--answer" => answer = true,
            "--answer-json" => answer_json = true,
            "--log" => options.log = true,
            "--cut" => {
                options.cut = args
                    .next()
                    .ok_or("missing cut interval")?
                    .parse()
                    .map_err(|_| "cut interval must be a nonnegative integer")?;
            }
            "--memo" => {
                options.memo_bits = args
                    .next()
                    .ok_or("missing memo bits")?
                    .parse()
                    .map_err(|_| "memo bits must be 0..=28")?;
                if options.memo_bits > 28 {
                    return Err("memo bits must be 0..=28".into());
                }
            }
            "--diag-shortcut" => options.diag_shortcut = true,
            "--stats" => {
                if !cfg!(feature = "stats") {
                    return Err("--stats requires cargo build --features stats".into());
                }
                stats = true;
            }
            "--direction" => {
                if direction.is_some() || all {
                    return Err("choose one direction option".into());
                }
                let k = args
                    .next()
                    .ok_or("missing direction")?
                    .parse::<u8>()
                    .map_err(|_| "direction must be 0..7")?;
                if k > 7 {
                    return Err("direction must be 0..7".into());
                }
                direction = Some(k);
            }
            "--all-directions" => {
                if all || direction.is_some() {
                    return Err("choose one direction option".into());
                }
                all = true;
            }
            "-h" | "--help" => {
                println!("{USAGE}");
                println!("--max-solutions N stops at the Nth solution. --known-solution FILE stops at a differing answer (answer JSON or a completed pzprv3 numlin file).");
                println!("--forbid-edge and --require-used accept zero-based original (x,y) coordinates and may be repeated. These constraints use raw paths with shortcut rules and memo disabled.");
                println!("Defaults: --cut 25 --memo 26; 0 disables either. Memo: 2^BITS 8-byte slots (26 = 512 MiB, 28 = 2 GiB), BITS 0..28. Diagonal shortcut defaults off.");
                println!("Threads default to 1. Parallel first solution is the first published by any worker and may differ from serial order. Directions run sequentially. --log writes steal events to stderr.");
                println!("--race B races eight directions; 1 adapts from 10000 to 10000000 steps. Explicit direction options skip the race. Race steps sum all candidates; steps include the winner's race work.");
                println!("--race-candidates N limits --race to the first N directions by row length (short-side rows first), frontier width, then closing rows; 0 (default) races all eight, N must be 0..=8; `edges` races one direction per starting edge, with rows along the short side on non-square boards. Requires --race.");
                println!("--cubes M --cube-json FILE [--cube-probes P]: split breadth-first with cut enabled and memo ignored. Only direction 0 (default in cube mode) is supported.");
                return Ok(());
            }
            _ => {
                if arg.starts_with('-') || file.replace(arg).is_some() {
                    return Err(format!("usage: {USAGE}"));
                }
            }
        }
    }
    if race_candidates_set && race.is_none() {
        return Err("--race-candidates requires --race".into());
    }
    if cubes.is_some() != cube_json.is_some() || (cubes.is_none() && cube_probes != 0) {
        return Err("use --cubes M --cube-json FILE together".into());
    }
    if cubes.is_some() && (all || race.is_some() || direction.unwrap_or(0) != 0) {
        return Err(
            "cube emission supports only --direction 0, without race or all-directions".into(),
        );
    }
    if cubes.is_some() && (known_file.is_some() || !query.is_empty()) {
        return Err("solution queries apply to solving a board, not cube emission".into());
    }
    let file = file.ok_or_else(|| format!("usage: {USAGE}"))?;
    let (puzzle, values) = if file.starts_with("https://") || file.starts_with("p?") {
        Puzzle::decode_url(&file)?
    } else {
        let text = fs::read_to_string(file).map_err(|e| e.to_string())?;
        let puzzle = Puzzle::parse(&text)?;
        let mut values = Vec::new();
        if answer || known_file.is_some() {
            for b in text.bytes().filter(u8::is_ascii_alphanumeric) {
                let value = match b {
                    b'1'..=b'9' => u16::from(b - b'0'),
                    b'a'..=b'z' => u16::from(b - b'a') + 10,
                    b'A'..=b'Z' => u16::from(b - b'A') + 36,
                    _ => continue,
                };
                if !values.contains(&value) {
                    values.push(value);
                }
            }
        }
        (puzzle, values)
    };
    if let Some(minimum) = cubes {
        let split = rowscan_dfs::generate_cubes(&puzzle, minimum, &options, cube_probes);
        fs::write(cube_json.unwrap(), split.to_json()).map_err(|e| e.to_string())?;
        println!(
            "cubes: {}  split steps: {}  elapsed: {:.6} s",
            split.cubes.len(),
            split.steps,
            split.elapsed_ms / 1000.0
        );
        println!("cube solutions: {}", split.solutions_while_splitting);
        return Ok(());
    }
    if !query.is_empty() {
        query.validate(&puzzle)?;
    }
    if let Some(path) = known_file {
        let text = fs::read_to_string(&path).map_err(|e| format!("{path}: {e}"))?;
        let text = text.trim_start_matches('\u{feff}');
        let links = if text.lines().next().map(str::trim) == Some("pzprv3") {
            let (embedded, labels, links) = Puzzle::decode_pzpr_answer(text)?;
            if embedded != puzzle || labels != values {
                return Err(format!("{path}: saved clues do not match the supplied puzzle"));
            }
            links
        } else {
            puzzle.parse_answer_json(text).map_err(|e| format!("{path}: {e}"))?
        };
        let diagnosis=puzzle.check_contact_json(&links,&values)?;
        if check_only { println!("{diagnosis}"); return Ok(()); }
        eprintln!("intended-contact-order {diagnosis}");
        query.known_solution=Some(links);
    }
    query.validate(&puzzle)?;
    let recommended = puzzle.recommended_direction();
    println!("recommended direction: {recommended}");
    let directions: Vec<_> = if all {
        (0..8).collect()
    } else {
        vec![direction.unwrap_or(recommended)]
    };
    for k in directions {
        let start = Instant::now();
        let raced = race
            .filter(|_| !all && direction.is_none())
            .map(|budget| solve_race_query(&puzzle, budget, &options, &query))
            .transpose()?;
        if let Some(ref race) = raced {
            #[cfg(feature = "race-rim")]
            println!("rim probe checks: {}\nrim probe hits: {}\nrim qualified: {}",
                race.rim_checks_hits.0, race.rim_checks_hits.1, race.rim_checks_hits.1 != 0);
            for candidate in &race.candidates {
                println!(
                    "[race] direction {}: steps {} progress {:.9} est {:.3}{}{}",
                    candidate.direction,
                    candidate.steps,
                    candidate.progress,
                    candidate.estimated_total,
                    if candidate.direction == recommended {
                        " (recommended)"
                    } else {
                        ""
                    },
                    if candidate.finished {
                        " (finished)"
                    } else {
                        ""
                    }
                );
            }
            println!(
                "race budget: {}\nrace steps: {}\nrace elapsed: {:.6} s\ntotal elapsed: {:.6} s",
                race.budget, race.race_steps, race.race_seconds, race.total_seconds
            );
            println!("steps convention: includes selected candidate race work");
        }
        let continuation = raced.as_ref().map(|r| r.continuation_seconds);
        let result = if let Some(race) = raced {
            race.outcome
        } else {
            solve_query(&puzzle, k, &options, &query)?
        };
        let elapsed = continuation.unwrap_or_else(|| start.elapsed().as_secs_f64());
        let k = result.direction;
        println!("direction: {k}\nsteps: {}\nsolutions: {}\nfirst-solution-has-empty: {}\nelapsed: {:.6} s",result.steps,result.solutions,
            match result.first_solution_has_empty {Some(true)=>"yes",Some(false)=>"no",None=>"n/a"},elapsed);
        if query.max_solutions.is_some() {
            println!("complete: {}", result.complete);
        }
        if query.known_solution.is_some() {
            let different = if result.different_solution.is_some() {
                "true"
            } else if result.complete {
                "false"
            } else {
                "unknown"
            };
            println!("different: {different}");
        }
        if options.memo_bits != 0 {
            println!(
                "memo hits: {}\nmemo stores: {}\nmemo slots: {}",
                result.memo_hits, result.memo_stores, result.memo_slots
            );
        }
        if options.threads > 1 {
            println!(
                "threads: {}\nsteals: {}\ncpu: {:.6} s\nclone: {:.6} s",
                result.threads, result.steals, result.cpu, result.clone_seconds
            );
            println!("first solution: first published by any worker; may differ from serial order");
        }
        #[cfg(feature = "stats")]
        if stats {
            print!("{}", result.stats);
        }
        #[cfg(not(feature = "stats"))]
        let _ = stats;
        let links = if query.known_solution.is_some() {
            &result.different_solution
        } else {
            &result.first_solution
        };
        if let Some(links) = links {
            if answer {
                println!("{}", puzzle.answer_text(links, &values));
            }
            if answer_json {
                println!("{}", puzzle.answer_json(links));
            }
        }
    }
    if query.contact_period!=0 {
        eprintln!("period-stats {:?}",rowscan_dfs::contact_period_totals());
    }
    Ok(())
}
fn main() {
    #[cfg(feature = "owner-stats")]
    struct Report;
    #[cfg(feature = "owner-stats")]
    impl Drop for Report { fn drop(&mut self) { eprintln!("rim owner [initial, live, only, label conflicts, reservation conflicts]: {:?}", rowscan_dfs::owner_counts()); } }
    #[cfg(feature = "owner-stats")]
    let _report = Report;
    if let Err(e) = run() {
        eprintln!("rowscan_dfs: {e}");
        process::exit(2);
    }
}
