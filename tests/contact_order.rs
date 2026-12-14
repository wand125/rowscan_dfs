use std::process::Command;

const PUZZLE: &str = "p?numlin/4/4/j2j12j1";

fn run(args: &[&str]) -> String {
    let output = Command::new(env!("CARGO_BIN_EXE_rowscan_dfs"))
        .args(args)
        .arg(PUZZLE)
        .output()
        .unwrap();
    assert!(output.status.success(), "{:?}", output.stderr);
    String::from_utf8(output.stdout).unwrap()
}

#[test]
fn intended_wiring_has_a_shorter_alternative() {
    let result = run(&["--check-contact-order", "reference/contact-order-answer.json"]);
    assert!(result.contains("\"status\":\"matched\""));
    assert!(result.contains("\"alternative\":{"));
    assert!(!result.contains("steps:"));
}

#[test]
fn completed_wirings_are_kept_between_periodic_checks() {
    for (extra, count) in [
        (vec![], "solutions: 2"),
        (vec!["--contact-period", "400", "--contact-recover"], "solutions: 2"),
    ] {
        let mut flags = vec!["--direction", "0", "--threads", "1", "--memo", "0"];
        flags.extend(extra);
        assert!(run(&flags).lines().any(|line| line == count));
    }
}


#[test]
fn pzpr_and_json_report_the_same_rewire() {
    let expected = run(&["--check-contact-order", "reference/contact-order-answer.json"]);
    let save = "reference/contact-order-answer.pzpr";
    assert_eq!(run(&["--check-contact-order", save]), expected);
    let result = Command::new(env!("CARGO_BIN_EXE_rowscan_dfs"))
        .args(["--check-contact-order", save]).output().unwrap();
    assert!(result.status.success());
    assert_eq!(String::from_utf8(result.stdout).unwrap(), expected);
}

#[test]
fn rectangular_save_checks_borders_and_connectivity() {
    use rowscan_dfs::Puzzle;
    let text = "pzprv3\nnumlin\n2\n3\n17 . .\n. . 17\n1 1\n-1 0\n0 0 1\n";
    let (p, labels, links) = Puzzle::decode_pzpr_answer(text).unwrap();
    assert_eq!((p.width, p.height), (3, 2));
    assert_eq!(labels, [17]);
    assert_eq!(links, [2, 10, 12, 0, 0, 1]);
    assert!(Puzzle::decode_pzpr_answer(&text.replace("0 0 1", "0 0 0")).is_err());
    assert!(Puzzle::decode_pzpr_answer(&text.replace("-1 0", "-1")).is_err());
}
