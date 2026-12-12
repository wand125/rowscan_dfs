#[path = "support/cli.rs"]
mod cli;
mod support;
use rowscan_dfs::{solve_race, solve_with, Options, Puzzle};
use std::process::Command;

fn same_rules_as_fixed_direction(race: &rowscan_dfs::RaceOutcome) -> bool {
    #[cfg(feature = "race-cut")]
    if race.cut_probe.2 { return false; }
    #[cfg(feature = "race-rim")]
    { race.rim_checks_hits.1 == 0 }
    #[cfg(not(feature = "race-rim"))]
    { let _ = race; true }
}

#[test]
fn random_races_preserve_selected_search() {
    let mut paused = 0;
    for seed in 0..2000 {
        let p = support::random_puzzle(seed);
        for threads in [1, 4] {
            for cut in [0, 25] {
                let options = Options {
                    threads,
                    cut,
                    ..Options::none()
                };
                let raced = solve_race(&p, 2, &options);
                let winner = &raced.candidates[raced.outcome.direction as usize];
                let serial = solve_with(
                    &p,
                    raced.outcome.direction,
                    &Options {
                        threads: 1,
                        ..options
                    },
                );
                assert_eq!(raced.outcome.solutions, serial.solutions, "seed {seed}");
                // outcome.steps includes the winner's raced work exactly once.
                let continuation_steps = raced.outcome.steps - winner.steps;
                if same_rules_as_fixed_direction(&raced) {
                    assert_eq!(continuation_steps + winner.steps, serial.steps, "seed {seed}");
                }
                paused += usize::from(!winner.finished);
                assert_eq!(
                    raced.race_steps,
                    raced.candidates.iter().map(|c| c.steps).sum()
                );
                for c in &raced.candidates {
                    assert!(c.steps <= 2);
                }
                #[cfg(feature = "stats")]
                assert_eq!(
                    raced
                        .outcome
                        .stats
                        .rows
                        .iter()
                        .map(|r| r.contradictions)
                        .sum::<u64>(),
                    raced.outcome.contradictions
                );
                if let Some(ref edges) = raced.outcome.first_solution {
                    support::validate_solution(&p, edges);
                }
            }
        }
        if (seed + 1) % 100 == 0 {
            eprintln!("race: {}/2000 boards × threads 1/4 × cut 0/25", seed + 1);
        }
    }
    assert!(paused > 0);
}

#[test]
fn memo_diag_adaptive_and_completed() {
    let p = Puzzle::parse(include_str!("../reference/ex3.txt")).unwrap();
    for threads in [1, 4, 8] {
        for budget in [1, 1000, 1_000_000] {
            let options = Options {
                cut: 5,
                memo_bits: 16,
                threads,
                diag_shortcut: true,
                log: false,
                race_candidates: 0,
            };
            let race = solve_race(&p, budget, &options);
            let serial = solve_with(
                &p,
                race.outcome.direction,
                &Options {
                    threads: 1,
                    ..options
                },
            );
            assert_eq!(race.outcome.solutions, serial.solutions);
            if threads == 1 && same_rules_as_fixed_direction(&race) {
                assert_eq!(race.outcome.steps, serial.steps);
                assert_eq!(race.outcome.memo_hits, serial.memo_hits);
                assert_eq!(race.outcome.memo_stores, serial.memo_stores);
            }
            support::validate_solution(&p, race.outcome.first_solution.as_ref().unwrap());
        }
    }
}

#[test]
fn frontier_width_limits_race_candidates() {
    for text in [
        include_str!("../reference/ex1.txt"),
        include_str!("../reference/ex3.txt"),
    ] {
        let p = Puzzle::parse(text).unwrap();
        let directions = p.directions_by_width();
        for count in [1, 3, 8] {
            for threads in [1, 4] {
                for budget in [1, 2] {
                    let options = Options {
                        race_candidates: count,
                        cut: 25,
                        memo_bits: 12,
                        threads,
                        ..Options::none()
                    };
                    let race = solve_race(&p, budget, &options);
                    assert_eq!(
                        race.candidates
                            .iter()
                            .map(|c| c.direction)
                            .collect::<Vec<_>>(),
                        directions[..count]
                    );
                    assert!(directions[..count].contains(&race.outcome.direction));
                    assert_eq!(
                        race.race_steps,
                        race.candidates.iter().map(|c| c.steps).sum()
                    );
                    let serial = solve_with(
                        &p,
                        race.outcome.direction,
                        &Options {
                            threads: 1,
                            ..options
                        },
                    );
                    assert_eq!(race.outcome.solutions, serial.solutions);
                    if threads == 1 && same_rules_as_fixed_direction(&race) {
                        assert_eq!(race.outcome.steps, serial.steps);
                        assert_eq!(race.outcome.memo_hits, serial.memo_hits);
                        assert_eq!(race.outcome.memo_stores, serial.memo_stores);
                        assert_eq!(race.outcome.first_solution, serial.first_solution);
                    }
                    support::validate_solution(&p, race.outcome.first_solution.as_ref().unwrap());
                }
            }
        }
    }
}

#[test]
fn cli_zero_candidates_preserves_existing_output() {
    // Captured before candidate filtering was added. Only wall-clock lines vary.
    #[cfg(not(feature = "race-rim"))]
    let expected = if cfg!(feature = "endpoint-entry-lookahead") {
        include_str!("fixtures/race_endpoint_entries.txt")
    } else if cfg!(feature = "endpoint-corner-lookahead") {
        include_str!("fixtures/race_endpoint_corners.txt")
    } else if cfg!(feature = "corner-lookahead") {
        include_str!("fixtures/race_open_corners.txt")
    } else {
        include_str!("fixtures/race_all_candidates.txt")
    };
    let mut implicit_output = None;
    for explicit_zero in [false, true] {
        let mut actual = String::new();
        for name in ["ex1", "ex3"] {
            for budget in ["2", "1"] {
                let mut command = Command::new(env!("CARGO_BIN_EXE_rowscan_dfs"));
                command.args([
                    "--race",
                    budget,
                    "--threads",
                    "1",
                    "--memo",
                    "0",
                    "--answer-json",
                ]);
                if explicit_zero {
                    command.args(["--race-candidates", "0"]);
                }
                let output = command
                    .arg(format!(
                        "{}/reference/{name}.txt",
                        env!("CARGO_MANIFEST_DIR")
                    ))
                    .output()
                    .unwrap();
                assert!(output.status.success());
                cli::assert_cli_stderr(&output.stderr);
                actual.push_str(&format!("{name} budget {budget}\n"));
                for line in String::from_utf8(output.stdout).unwrap().lines() {
                    if !["race elapsed:", "total elapsed:", "elapsed:"]
                        .iter()
                        .any(|prefix| line.starts_with(prefix))
                    {
                        actual.push_str(line);
                        actual.push('\n');
                    }
                }
            }
        }
        #[cfg(not(any(feature = "race-rim", feature = "race-cut")))]
        assert_eq!(actual.as_bytes(), expected.as_bytes());
        #[cfg(all(feature = "race-cut", not(feature = "race-rim")))]
        {
            // Probe output and complete wiring must still match. Only the
            // continuation step count can change when the stronger cut fires.
            let stable = |text: &str| text.lines()
                .filter(|s| !s.starts_with("steps: "))
                .collect::<Vec<_>>().join("\n");
            assert_eq!(stable(&actual), stable(expected));
            assert_eq!(actual.matches("\nsteps: ").count(), 4);
        }
        #[cfg(feature = "race-rim")]
        assert_eq!(actual.matches("rim probe hits:").count(), 4);
        if let Some(implicit) = implicit_output.as_ref() {
            assert_eq!(&actual, implicit);
        } else {
            implicit_output = Some(actual);
        }
    }
}

#[test]
fn cli_race_candidates_validation_and_output() {
    let bin = env!("CARGO_BIN_EXE_rowscan_dfs");
    let file = concat!(env!("CARGO_MANIFEST_DIR"), "/reference/ex3.txt");
    for args in [
        vec!["--race-candidates"],
        vec!["--race", "2", "--race-candidates", "9", file],
        vec!["--race", "2", "--race-candidates", "-1", file],
        vec!["--race", "2", "--race-candidates", "bad", file],
        vec![
            "--race",
            "2",
            "--race-candidates",
            "18446744073709551616",
            file,
        ],
    ] {
        let output = Command::new(bin).args(args).output().unwrap();
        assert_eq!(output.status.code(), Some(2));
        assert!(output.stdout.is_empty());
        assert_eq!(String::from_utf8(output.stderr).unwrap().lines().count(), 1);
    }
    for count in ["0", "3"] {
        let output = Command::new(bin)
            .args(["--race-candidates", count, file])
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(2));
        assert_eq!(
            output.stderr,
            b"rowscan_dfs: --race-candidates requires --race\n"
        );
    }
    let output = Command::new(bin)
        .args(["--race-candidates", "3", "--race", "2", "--memo", "0", file])
        .output()
        .unwrap();
    assert!(output.status.success());
    let text = String::from_utf8(output.stdout).unwrap();
    let directions: Vec<u8> = text
        .lines()
        .filter_map(|line| line.strip_prefix("[race] direction "))
        .map(|line| line.split_once(':').unwrap().0.parse().unwrap())
        .collect();
    let p = Puzzle::parse(include_str!("../reference/ex3.txt")).unwrap();
    assert_eq!(directions, p.directions_by_width()[..3]);
    let winner: u8 = text
        .lines()
        .find_map(|l| l.strip_prefix("direction: "))
        .unwrap()
        .parse()
        .unwrap();
    assert!(directions.contains(&winner));
}

#[test]
fn cli_race_and_overrides() {
    let bin = env!("CARGO_BIN_EXE_rowscan_dfs");
    let file = concat!(env!("CARGO_MANIFEST_DIR"), "/reference/ex1.txt");
    for args in [
        vec!["--race"],
        vec!["--race", "0", file],
        vec!["--race", "-1", file],
        vec!["--race", "bad", file],
        vec!["--race", "18446744073709551616", file],
    ] {
        assert_eq!(
            Command::new(bin).args(args).output().unwrap().status.code(),
            Some(2)
        );
    }
    let out = Command::new(bin)
        .args(["--race", "1", "--threads", "4", "--memo", "0", file])
        .output()
        .unwrap();
    assert!(out.status.success());
    let text = String::from_utf8(out.stdout).unwrap();
    assert_eq!(
        text.lines()
            .filter(|l| l.starts_with("[race] direction"))
            .count(),
        8
    );
    for field in [
        "race budget:",
        "race steps:",
        "total elapsed:",
        "direction:",
        "elapsed:",
    ] {
        assert!(text.lines().any(|l| l.starts_with(field)));
    }
    for flag in [vec!["--direction", "3"], vec!["--all-directions"]] {
        let run = |race: bool| {
            let mut args = vec!["--memo", "0"];
            if race {
                args.extend(["--race", "1"]);
            }
            args.extend(flag.iter().copied());
            args.push(file);
            let out = Command::new(bin).args(args).output().unwrap();
            assert!(out.status.success());
            String::from_utf8(out.stdout)
                .unwrap()
                .lines()
                .filter(|l| !l.starts_with("elapsed:"))
                .collect::<Vec<_>>()
                .join("\n")
        };
        assert_eq!(run(true), run(false));
    }
}

#[test]
fn edge_race_candidates() {
    use rowscan_dfs::RACE_EDGES;
    let square = Puzzle::parse(include_str!("../reference/ex3.txt")).unwrap();
    assert_eq!(square.width, square.height);
    assert_eq!(square.edge_directions(), [0, 1, 4, 3]);
    let wide = Puzzle::parse("---\n1.1\n2.2\n---\n").unwrap();
    assert_eq!(wide.edge_directions(), [1, 5, 3, 7]);
    for d in wide.edge_directions() {
        // Rows of the transformed board run along the short side.
        assert_eq!(wide.transformed(d).width, 2);
    }
    let tall = Puzzle::parse("--\n12\n..\n12\n--\n").unwrap();
    assert_eq!(tall.edge_directions(), [0, 2, 4, 6]);
    for d in tall.edge_directions() {
        assert_eq!(tall.transformed(d).width, 2);
    }
    for (p, budget) in [(&square, 1), (&square, 2), (&wide, 1), (&tall, 1)] {
        let options = Options {
            race_candidates: RACE_EDGES,
            cut: 25,
            memo_bits: 12,
            threads: 2,
            ..Options::none()
        };
        let race = solve_race(p, budget, &options);
        let raced: Vec<u8> = race.candidates.iter().map(|c| c.direction).collect();
        assert_eq!(raced, p.edge_directions().to_vec());
        assert!(raced.contains(&race.outcome.direction));
        let serial = solve_with(
            p,
            race.outcome.direction,
            &Options {
                threads: 1,
                ..options
            },
        );
        assert_eq!(race.outcome.solutions, serial.solutions);
    }
}
