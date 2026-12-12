pub fn assert_cli_stderr(stderr: &[u8]) {
    #[cfg(not(feature = "owner-stats"))]
    assert!(stderr.is_empty(), "{stderr:?}");

    #[cfg(feature = "owner-stats")]
    {
        // The diagnostic build prints one five-counter summary on successful exit.
        let text = std::str::from_utf8(stderr).unwrap();
        let values = text
            .strip_prefix("rim owner [initial, live, only, label conflicts, reservation conflicts]: [")
            .and_then(|s| s.strip_suffix("]\n"))
            .expect("expected exactly one owner report");
        let counts = values.split(", ").map(|v| v.parse::<u64>().unwrap());
        assert_eq!(counts.collect::<Vec<_>>().len(), 5);
    }
}
